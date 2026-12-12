//! Changes to a document in JSON: each one about one object, by its id and
//! where it is, and each one with the change that takes it back. That is
//! what an agent sends, what can be undone, and what the difference between
//! two states of a document comes to.
//!
//! A change is written as JSON:
//!
//! ```json
//! { "do": "set", "in": "p1", "id": "photo",
//!   "to": { "x": 40, "transform": { "rotation": 15 }, "shadow": { "color": "#00000040", "x": 2, "y": 4, "blur": 3 } } }
//! ```
//!
//! `in` names what holds the object — a page, a spread, a master or a group;
//! left out, the object is looked for everywhere and has to be found once.
//! A field in `to` replaces the whole field that was there.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::error::Error;
use super::model::Project;

/// One change to the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Fields of an object set over what is there; `unset` takes fields
    /// away first.
    Set {
        #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
        id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unset: Vec<String>,
        to: Value,
    },
    /// A new object, last in `to` (a page, a spread, a master or a group),
    /// or before the object `before`.
    Add {
        to: String,
        object: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
    },
    Remove {
        #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
        id: String,
    },
    /// The object taken out of its place and put back before `before`
    /// (last, when that is left out).
    Order {
        #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
    },
    /// Fields of the document itself set over what is there: `name`,
    /// `light`, `styles`.
    Document {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unset: Vec<String>,
        to: Value,
    },
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let keys = |value: &Value| value.as_object().map(|fields| fields.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let held = |owner: &Option<String>| owner.as_deref().map(|owner| format!(" in {owner}")).unwrap_or_default();
        match self {
            Self::Set { owner, id, unset, to } => {
                write!(f, "set {id}{}: {}", held(owner), keys(to))?;
                if !unset.is_empty() {
                    write!(f, ", without {}", unset.join(", "))?;
                }
                Ok(())
            }
            Self::Add { to, object, before } => write!(f, "add {} to {to}{}", id_of(object).unwrap_or("?"), before.as_deref().map(|before| format!(" before {before}")).unwrap_or_default()),
            Self::Remove { owner, id } => write!(f, "remove {id}{}", held(owner)),
            Self::Order { owner, id, before } => write!(f, "move {id}{} before {}", held(owner), before.as_deref().unwrap_or("the end")),
            Self::Document { unset, to } => write!(f, "document: {}{}", keys(to), if unset.is_empty() { String::new() } else { format!(", without {}", unset.join(", ")) }),
        }
    }
}

/// A change, and the one that takes it back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    #[serde(rename = "do")]
    pub forward: Change,
    pub undo: Change,
}

/// The value at a pointer like `/pages/0/objects/3`.
fn at<'a>(root: &'a Value, pointer: &str) -> Option<&'a Value> {
    let mut here = root;
    for step in pointer.split('/').skip(1) {
        here = match here {
            Value::Array(items) => items.get(step.parse::<usize>().ok()?)?,
            Value::Object(fields) => fields.get(step)?,
            _ => return None,
        };
    }
    Some(here)
}

/// [`at`], to change.
fn at_mut<'a>(root: &'a mut Value, pointer: &str) -> Option<&'a mut Value> {
    let mut here = root;
    for step in pointer.split('/').skip(1) {
        here = match here {
            Value::Array(items) => {
                let index = step.parse::<usize>().ok()?;
                items.get_mut(index)?
            }
            Value::Object(fields) => fields.get_mut(step)?,
            _ => return None,
        };
    }
    Some(here)
}

fn id_of(object: &Value) -> Option<&str> {
    object.get("id").and_then(Value::as_str)
}

/// The lists of objects of a document: for each, the id of what holds it
/// and a pointer to the list. A group holds one of its own, at any depth.
fn lists(root: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, field) in [("pages", "objects"), ("spreads", "objects"), ("masters", "objects")] {
        if let Some(items) = root.get(key).and_then(Value::as_array) {
            for (index, item) in items.iter().enumerate() {
                if let Some(id) = id_of(item) {
                    out.push((id.to_owned(), format!("/{key}/{index}/{field}")));
                }
            }
        }
    }
    let mut seen = 0;
    while seen < out.len() {
        let pointer = out[seen].1.clone();
        if let Some(children) = at(root, &pointer).and_then(Value::as_array) {
            for (index, child) in children.iter().enumerate() {
                if child.get("kind").and_then(Value::as_str) == Some("group") {
                    if let Some(id) = id_of(child) {
                        out.push((id.to_owned(), format!("{pointer}/{index}/children")));
                    }
                }
            }
        }
        seen += 1;
    }
    out
}

/// A pointer to an object split into the pointer to its list and its place
/// in it.
fn split(pointer: &str) -> (String, usize) {
    let (list, index) = pointer.rsplit_once('/').unwrap_or(("", "0"));
    (list.to_owned(), index.parse().unwrap_or(0))
}

/// Where the object is: a pointer to it and the id of what holds it. It is
/// found once, or what is wrong with it is said.
fn found(root: &Value, owner: Option<&str>, id: &str) -> Result<(String, String), Error> {
    let lists = lists(root);
    let scopes: Vec<&(String, String)> = match owner {
        Some(owner) => {
            let known: Vec<&(String, String)> = lists.iter().filter(|(name, _)| name == owner).collect();
            if known.is_empty() {
                return Err(Error::Project(format!("there is no page, spread, master or group named {owner:?}")));
            }
            known
        }
        None => lists.iter().collect(),
    };
    let hits: Vec<(String, String)> = scopes
        .iter()
        .filter_map(|(name, pointer)| {
            let index = at(root, pointer)?.as_array()?.iter().position(|object| id_of(object) == Some(id))?;
            Some((format!("{pointer}/{index}"), (*name).clone()))
        })
        .collect();
    let place = owner.map_or_else(|| " anywhere".to_owned(), |owner| format!(" in {owner:?}"));
    match hits.as_slice() {
        [(pointer, name)] => Ok((pointer.clone(), name.clone())),
        [] => Err(Error::Project(format!("there is no object {id:?}{place}"))),
        many => Err(Error::Project(format!(
            "object {id:?} is in more than one place: {}",
            many.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(", ")
        ))),
    }
}

fn fields<'a>(value: &'a Value, what: &str) -> Result<&'a Map<String, Value>, Error> {
    value.as_object().ok_or_else(|| Error::Project(format!("what {what} are set to has to be an object of fields")))
}

impl Change {
    /// The change made to the document's JSON. Nothing is checked here
    /// beyond the change finding what it is about.
    fn make(&self, root: &mut Value) -> Result<(), Error> {
        match self {
            Self::Set { owner, id, unset, to } => {
                let (pointer, _) = found(root, owner.as_deref(), id)?;
                let set = fields(to, &format!("{id} has"))?;
                let Some(object) = at_mut(root, &pointer).and_then(Value::as_object_mut) else {
                    return Err(Error::Project(format!("object {id:?} is not an object")));
                };
                for key in unset {
                    object.remove(key);
                }
                for (key, value) in set {
                    object.insert(key.clone(), value.clone());
                }
            }
            Self::Add { to, object, before } => {
                let list = lists(root).into_iter().find(|(name, _)| name == to).map(|(_, pointer)| pointer).ok_or_else(|| Error::Project(format!("there is no page, spread, master or group named {to:?}")))?;
                let new = id_of(object).ok_or_else(|| Error::Project("an object added has to have an id".into()))?.to_owned();
                let items = at_mut(root, &list).and_then(Value::as_array_mut).ok_or_else(|| Error::Project(format!("{to:?} holds no objects")))?;
                let place = |items: &[Value]| match before {
                    Some(before) => items.iter().position(|item| id_of(item) == Some(before)).ok_or_else(|| Error::Project(format!("there is no object {before:?} in {to} to go before"))),
                    None => Ok(items.len()),
                };
                let at = place(items)?;
                if items.iter().any(|item| id_of(item) == Some(&new)) {
                    return Err(Error::Project(format!("object {new:?} is already in {to}")));
                }
                items.insert(at, object.clone());
            }
            Self::Remove { owner, id } => {
                let (pointer, _) = found(root, owner.as_deref(), id)?;
                let (list, index) = split(&pointer);
                let items = at_mut(root, &list).and_then(Value::as_array_mut).ok_or_else(|| Error::Project(format!("{id:?} is not in a list of objects")))?;
                items.remove(index);
            }
            Self::Order { owner, id, before } => {
                let (pointer, _) = found(root, owner.as_deref(), id)?;
                let (list, index) = split(&pointer);
                let items = at_mut(root, &list).and_then(Value::as_array_mut).ok_or_else(|| Error::Project(format!("{id:?} is not in a list of objects")))?;
                let moved = items.remove(index);
                let place = match before {
                    Some(before) => items.iter().position(|item| id_of(item) == Some(before)).ok_or_else(|| Error::Project(format!("there is no object {before:?} where {id:?} is, to go before")))?,
                    None => items.len(),
                };
                items.insert(place, moved);
            }
            Self::Document { unset, to } => {
                let set = fields(to, "the document has")?;
                let Some(document) = root.as_object_mut() else {
                    return Err(Error::Project("the document is not an object".into()));
                };
                for key in unset {
                    document.remove(key);
                }
                for (key, value) in set {
                    document.insert(key.clone(), value.clone());
                }
            }
        }
        Ok(())
    }
}

/// What each key of `keys` holds in `fields`, and which of them it does not
/// hold.
fn before_hand(fields: &Map<String, Value>, keys: impl IntoIterator<Item = String>) -> (Value, Vec<String>) {
    let mut was = Map::new();
    let mut gone = Vec::new();
    for key in keys {
        match fields.get(&key) {
            Some(value) => {
                was.insert(key, value.clone());
            }
            None => {
                if !gone.contains(&key) {
                    gone.push(key);
                }
            }
        }
    }
    (Value::Object(was), gone)
}

/// The change that takes `change` back, read off the document as it is
/// before it.
fn reverse(root: &Value, change: &Change) -> Result<Change, Error> {
    match change {
        Change::Set { owner, id, unset, to } => {
            let (pointer, name) = found(root, owner.as_deref(), id)?;
            let Some(object) = at(root, &pointer).and_then(Value::as_object) else {
                return Err(Error::Project(format!("object {id:?} is not an object")));
            };
            let keys = unset.iter().cloned().chain(to.as_object().map(Map::keys).into_iter().flatten().cloned());
            let (was, gone) = before_hand(object, keys);
            Ok(Change::Set { owner: Some(name), id: id.clone(), unset: gone, to: was })
        }
        Change::Add { to, object, .. } => Ok(Change::Remove { owner: Some(to.clone()), id: id_of(object).ok_or_else(|| Error::Project("an object added has to have an id".into()))?.to_owned() }),
        Change::Remove { owner, id } => {
            let (pointer, name) = found(root, owner.as_deref(), id)?;
            let (list, index) = split(&pointer);
            let items = at(root, &list).and_then(Value::as_array).ok_or_else(|| Error::Project(format!("{id:?} is not in a list of objects")))?;
            let object = items.get(index).ok_or_else(|| Error::Project(format!("{id:?} is not where it was found")))?;
            let after = items.get(index + 1).and_then(id_of).map(str::to_owned);
            Ok(Change::Add { to: name, object: object.clone(), before: after })
        }
        Change::Order { owner, id, .. } => {
            let (pointer, name) = found(root, owner.as_deref(), id)?;
            let (list, index) = split(&pointer);
            let after = at(root, &list).and_then(Value::as_array).and_then(|items| items.get(index + 1)).and_then(id_of).map(str::to_owned);
            Ok(Change::Order { owner: Some(name), id: id.clone(), before: after })
        }
        Change::Document { unset, to } => {
            let keys = unset.iter().cloned().chain(to.as_object().map(Map::keys).into_iter().flatten().cloned());
            let (was, gone) = before_hand(fields(root, "the document has")?, keys);
            Ok(Change::Document { unset: gone, to: was })
        }
    }
}

/// The document as its JSON says it is: one this version understands, and
/// one that holds together.
fn read(root: &Value) -> Result<Project, Error> {
    let project: Project = serde_json::from_value(root.clone()).map_err(|why| Error::Project(format!("the change does not leave a document this version understands: {why}")))?;
    project.validate()?;
    Ok(project)
}

fn json(project: &Project) -> Result<Value, Error> {
    serde_json::to_value(project).map_err(|why| Error::Project(format!("the document could not be written as JSON: {why}")))
}

/// `change` against the document as it is, with the change that takes it
/// back. One that cannot be made, or that would not leave a document,
/// is refused here, and nothing is changed.
pub fn plan(project: &Project, change: Change) -> Result<Edit, Error> {
    let root = json(project)?;
    let undo = reverse(&root, &change)?;
    let forward = named(&root, &change)?;
    let mut next = root;
    change.make(&mut next)?;
    read(&next)?;
    Ok(Edit { forward, undo })
}

/// `change` with the owner it left out said: the page, spread, master or
/// group that holds what the change is about.
fn named(root: &Value, change: &Change) -> Result<Change, Error> {
    let holder = |owner: &Option<String>, id: &str| match owner {
        Some(owner) => Ok::<String, Error>(owner.clone()),
        None => Ok(found(root, None, id)?.1),
    };
    Ok(match change.clone() {
        Change::Set { owner, id, unset, to } => Change::Set { owner: Some(holder(&owner, &id)?), id, unset, to },
        Change::Remove { owner, id } => Change::Remove { owner: Some(holder(&owner, &id)?), id },
        Change::Order { owner, id, before } => Change::Order { owner: Some(holder(&owner, &id)?), id, before },
        change @ (Change::Add { .. } | Change::Document { .. }) => change,
    })
}

/// Makes the change. The document is what it is afterwards, whole.
pub fn apply(project: &mut Project, change: &Change) -> Result<(), Error> {
    let mut root = json(project)?;
    change.make(&mut root)?;
    *project = read(&root)?;
    Ok(())
}

/// What was changed, in order, and what of it was taken back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    changes: Vec<Edit>,
    taken_back: Vec<Edit>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many changes are in it that were not taken back.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Makes `change` and keeps what takes it back. A change taken back is
    /// forgotten: the next one made starts a new road.
    pub fn apply(&mut self, project: &mut Project, change: Change) -> Result<(), Error> {
        let edit = plan(project, change)?;
        apply(project, &edit.forward)?;
        self.changes.push(edit);
        self.taken_back.clear();
        Ok(())
    }

    /// Takes the last change back. `false` when there is none to take back.
    pub fn undo(&mut self, project: &mut Project) -> Result<bool, Error> {
        let Some(edit) = self.changes.pop() else { return Ok(false) };
        apply(project, &edit.undo)?;
        self.taken_back.push(edit);
        Ok(true)
    }

    /// Makes again the last change taken back. `false` when there is none.
    pub fn redo(&mut self, project: &mut Project) -> Result<bool, Error> {
        let Some(edit) = self.taken_back.pop() else { return Ok(false) };
        apply(project, &edit.forward)?;
        self.changes.push(edit);
        Ok(true)
    }
}

/// What took one state of a document to another, object by object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    /// In the order that takes the first state to the second.
    pub edits: Vec<Edit>,
    /// What differs where no object is: a page's size, a master a page
    /// names, an asset. Pointers into the document's JSON, as `/pages/0/width`.
    pub elsewhere: Vec<String>,
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for edit in &self.edits {
            writeln!(f, "{}", edit.forward)?;
        }
        for pointer in &self.elsewhere {
            writeln!(f, "beyond objects: {pointer}")?;
        }
        Ok(())
    }
}

/// What in `object` is not as in `was`, both ways: the fields to set and
/// the ones to take away, and then the same for the way back.
fn apart(was: &Value, object: &Value) -> Option<(Value, Vec<String>, Value, Vec<String>)> {
    if was == object {
        return None;
    }
    let (was, object) = (fields(was, "an object has").ok()?, fields(object, "an object has").ok()?);
    let mut to = Map::new();
    let mut unset = Vec::new();
    for (key, value) in object {
        if was.get(key) != Some(value) {
            to.insert(key.clone(), value.clone());
        }
    }
    for key in was.keys() {
        if !object.contains_key(key) {
            unset.push(key.clone());
        }
    }
    let keys = unset.iter().cloned().chain(to.keys().cloned());
    let (back, gone) = before_hand(was, keys);
    Some((Value::Object(to), unset, back, gone))
}

/// Whether two objects are one: they have ids, and the same one.
fn same(object: &Value, other: &Value) -> bool {
    id_of(object).is_some() && id_of(object) == id_of(other)
}

/// What took `before` to `after`. Every change in it can be made on `before`
/// — it comes to `after` — and every one of them taken back.
pub fn diff(before: &Project, after: &Project) -> Result<Diff, Error> {
    let (was, now) = (json(before)?, json(after)?);
    let mut diff = Diff::default();
    let was_lists = lists(&was);
    let now_lists = lists(&now);
    for (owner, pointer) in &now_lists {
        let Some((_, was_pointer)) = was_lists.iter().find(|(name, _)| name == owner) else {
            // A page, a spread or a master that was not there: its objects wait for it. A group that came is an object, and came as one.
            if pointer.ends_with("/objects") {
                diff.elsewhere.push(format!("/{owner}"));
            }
            continue;
        };
        let not_a_list = || Error::Project(format!("{owner}'s objects are not a list"));
        let (old, new): (&Vec<Value>, &Vec<Value>) = (
            at(&was, was_pointer).and_then(Value::as_array).ok_or_else(not_a_list)?,
            at(&now, pointer).and_then(Value::as_array).ok_or_else(not_a_list)?,
        );
        let id = |object: &Value| id_of(object).unwrap_or_default().to_owned();
        // What is in both: its fields, then where it stands among the others that stayed.
        let common: Vec<&Value> = new.iter().filter(|object| old.iter().any(|was| same(object, was))).collect();
        for object in &common {
            let was_object = old.iter().find(|was| same(object, was)).expect("it is in both, as was just seen");
            if let Some((to, unset, back, gone)) = apart(was_object, object) {
                let (owner, id) = (Some(owner.clone()), id(object));
                diff.edits.push(Edit { forward: Change::Set { owner: owner.clone(), id: id.clone(), unset, to }, undo: Change::Set { owner, id, unset: gone, to: back } });
            }
        }
        let mut order: Vec<String> = old.iter().filter(|was| new.iter().any(|object| same(object, was))).map(id).collect();
        for object in &common {
            let id = id(object);
            if order.first().map(String::as_str) != Some(id.as_str()) {
                let at = order.iter().position(|other| *other == id).expect("it is in both lists");
                let after = order.get(at + 1).cloned();
                diff.edits.push(Edit {
                    forward: Change::Order { owner: Some(owner.clone()), id: id.clone(), before: order.first().cloned() },
                    undo: Change::Order { owner: Some(owner.clone()), id: id.clone(), before: after },
                });
                order.remove(at);
                order.insert(0, id);
            }
            order.remove(0);
        }
        // What came, and what went.
        for object in new.iter().filter(|object| !old.iter().any(|was| same(object, was))) {
            diff.edits.push(Edit { forward: Change::Add { to: owner.clone(), object: object.clone(), before: None }, undo: Change::Remove { owner: Some(owner.clone()), id: id(object) } });
        }
        for object in old.iter().filter(|was| !new.iter().any(|object| same(object, was))) {
            diff.edits.push(Edit { forward: Change::Remove { owner: Some(owner.clone()), id: id(object) }, undo: Change::Add { to: owner.clone(), object: object.clone(), before: None } });
        }
    }
    for (name, pointer) in &was_lists {
        // A group that went went as an object.
        if pointer.ends_with("/objects") && !now_lists.iter().any(|(other, _)| other == name) {
            diff.elsewhere.push(format!("/{name}"));
        }
    }
    // The document's own fields that an object does not hold.
    for key in ["name", "light", "styles"] {
        if was.get(key) != now.get(key) {
            let (back, gone) = before_hand(fields(&was, "the document has")?, [key.to_owned()]);
            diff.edits.push(Edit {
                forward: Change::Document { unset: Vec::new(), to: Value::Object(Map::from_iter([(key.to_owned(), now.get(key).cloned().unwrap_or(Value::Null))])) },
                undo: Change::Document { unset: gone, to: back },
            });
        }
    }
    // What differs where no object is.
    for key in ["assets", "version"] {
        if was.get(key) != now.get(key) {
            diff.elsewhere.push(format!("/{key}"));
        }
    }
    for (key, _) in [("pages", ()), ("spreads", ()), ("masters", ())] {
        let Some(items) = now.get(key).and_then(Value::as_array) else { continue };
        for (index, item) in items.iter().enumerate() {
            let was_item = at(&was, &format!("/{key}")).and_then(Value::as_array).and_then(|items| items.iter().find(|other| same(other, item)));
            let (Some(fields_now), Some(fields_was)) = (item.as_object(), was_item.and_then(Value::as_object)) else { continue };
            let mut fields: Vec<&String> = fields_now.keys().chain(fields_was.keys()).collect();
            fields.sort();
            fields.dedup();
            for field in fields {
                if field != "objects" && fields_was.get(field) != fields_now.get(field) {
                    diff.elsewhere.push(format!("/{key}/{index}/{field}"));
                }
            }
        }
    }
    Ok(diff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::model::{Asset, Content, Fit, Object, Page, Picture, Shadow};

    fn image(id: &str, x: f64) -> Object {
        Object::new(id, Content::Image(Picture { asset: "photo".into(), fit: Fit::Fill })).at(x, 10.0, 50.0, 50.0)
    }

    fn book() -> Project {
        let mut project = Project::new("Book");
        let mut page = Page::new("p1", 200.0, 200.0);
        page.objects = vec![image("a", 0.0), image("b", 60.0), image("c", 120.0)];
        project.pages.push(page);
        project.assets.push(Asset { id: "photo".into(), ..Default::default() });
        project
    }

    fn object<'a>(project: &'a Project, id: &str) -> &'a Object {
        project.pages[0].objects.iter().find(|object| object.id == id).unwrap()
    }

    fn read(json: &str) -> Result<Change, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn a_change_sets_fields_and_its_reverse_brings_them_back() {
        let before = book();
        let change = read(r#"{"do":"set","in":"p1","id":"b","to":{"x":40,"transform":{"rotation":15}}}"#).unwrap();
        let edit = plan(&before, change).unwrap();
        let mut project = before.clone();
        apply(&mut project, &edit.forward).unwrap();
        assert_eq!((object(&project, "b").x, object(&project, "b").transform.rotation, object(&project, "b").transform.scale_x), (40.0, 15.0, 1.0));
        // A field is replaced whole: the turn kept its scale, which is the default.
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);
        assert_eq!(edit.forward.to_string(), "set b in p1: transform, x");
    }

    #[test]
    fn a_field_that_was_not_there_is_taken_away_by_the_reverse() {
        let before = book();
        let change = read(r##"{"do":"set","id":"b","to":{"shadow":{"color":"#00000040","x":2,"y":4,"blur":3},"name":"B"},"unset":["x"]}"##).unwrap();
        let edit = plan(&before, change).unwrap();
        // The way back puts back what was there: no name of its own, no shadow, its old place.
        assert_eq!(edit.undo.to_string(), "set b in p1: name, shadow, x");
        let mut project = before.clone();
        apply(&mut project, &edit.forward).unwrap();
        assert_eq!(object(&project, "b").x, 0.0);
        assert!(object(&project, "b").shadow.as_ref().unwrap().blur == 3.0);
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);
    }

    #[test]
    fn an_object_is_added_removed_and_moved() {
        let before = book();
        let added = serde_json::to_value(image("new", 180.0)).unwrap();
        let edit = plan(&before, Change::Add { to: "p1".into(), object: added, before: Some("a".into()) }).unwrap();
        let mut project = before.clone();
        apply(&mut project, &edit.forward).unwrap();
        let ids: Vec<&str> = project.pages[0].objects.iter().map(|object| object.id.as_str()).collect();
        assert_eq!(ids, ["new", "a", "b", "c"]);
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);

        // Taken out from the middle, and put back where it was: before what followed it.
        let edit = plan(&project, Change::Remove { owner: Some("p1".into()), id: "b".into() }).unwrap();
        apply(&mut project, &edit.forward).unwrap();
        assert_eq!(project.pages[0].objects.len(), 2);
        assert_eq!(edit.undo.to_string(), "add b to p1 before c");
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);

        // Moved to the front, and back to where it was.
        let edit = plan(&project, Change::Order { owner: None, id: "c".into(), before: Some("a".into()) }).unwrap();
        apply(&mut project, &edit.forward).unwrap();
        assert_eq!(object(&project, "c").x, 120.0);
        let ids: Vec<&str> = project.pages[0].objects.iter().map(|object| object.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);
        assert_eq!(edit.forward.to_string(), "move c in p1 before a");
    }

    #[test]
    fn an_object_inside_a_group_is_found_by_its_group() {
        let mut project = Project::new("Book");
        let mut page = Page::new("p1", 200.0, 200.0);
        page.objects = vec![
            image("a", 0.0),
            Object::new("box", Content::Group(crate::hybrid::model::GroupContent { children: vec![image("first", 5.0), image("inner", 9.0)], ..Default::default() })).at(0.0, 80.0, 150.0, 50.0),
        ];
        project.pages.push(page);
        project.assets.push(Asset { id: "photo".into(), ..Default::default() });
        // Inside the group it is found by the group's name.
        let edit = plan(&project, read(r#"{"do":"set","in":"box","id":"first","to":{"x":6}}"#).unwrap()).unwrap();
        assert_eq!(edit.forward.to_string(), "set first in box: x");
        // An id in two places, which a document is refused for, names neither: a change about it is not made.
        let Content::Group(group) = &mut project.pages[0].objects[1].content else { panic!("a group") };
        group.children[0].id = "a".into();
        let why = plan(&project, read(r#"{"do":"set","id":"a","to":{"x":1}}"#).unwrap()).unwrap_err();
        assert!(why.to_string().contains("is in more than one place: p1, box"), "{why}");
        let Content::Group(group) = &mut project.pages[0].objects[1].content else { panic!("a group") };
        group.children[0].id = "first".into();
        let edit = plan(&project, read(r#"{"do":"set","in":"box","id":"inner","to":{"y":33}}"#).unwrap()).unwrap();
        let mut after = project.clone();
        apply(&mut after, &edit.forward).unwrap();
        let Content::Group(group) = &after.pages[0].objects[1].content else { panic!("a group") };
        assert_eq!(group.children[1].y, 33.0);
        apply(&mut after, &edit.undo).unwrap();
        assert_eq!(after, project);
        // And one is added to the group, before its last.
        let edit = plan(&project, Change::Add { to: "box".into(), object: serde_json::to_value(image("late", 0.0)).unwrap(), before: Some("inner".into()) }).unwrap();
        apply(&mut project, &edit.forward).unwrap();
        let Content::Group(group) = &project.pages[0].objects[1].content else { panic!("a group") };
        assert_eq!(group.children.iter().map(|child| child.id.as_str()).collect::<Vec<_>>(), ["first", "late", "inner"]);
    }

    #[test]
    fn a_change_that_cannot_be_made_is_refused_and_nothing_changes() {
        let project = book();
        // Read, and then refused: nothing is found for it to be about, or it would not leave a document.
        for json in [
            r#"{"do":"set","in":"p1","id":"nope","to":{"x":1}}"#,
            r#"{"do":"set","in":"nope","id":"a","to":{"x":1}}"#,
            r#"{"do":"set","in":"p1","id":"a","to":[1,2]}"#,
            r#"{"do":"remove","in":"p1","id":"nope"}"#,
            r#"{"do":"add","to":"p1","object":{"kind":"image","asset":"photo","id":"a"}}"#,
            r#"{"do":"add","to":"p1","object":{"kind":"image","asset":"photo","id":"z"},"before":"nope"}"#,
            r#"{"do":"add","to":"p1","object":{"kind":"image","asset":"photo"}}"#,
            r#"{"do":"add","to":"nope","object":{"kind":"image","asset":"photo","id":"z"}}"#,
            r#"{"do":"order","in":"p1","id":"a","before":"nope"}"#,
            // A frame of nothing is not a document that holds together.
            r#"{"do":"set","in":"p1","id":"a","to":{"width":-5}}"#,
            // A field this version does not know.
            r#"{"do":"set","in":"p1","id":"a","to":{"shdow":{}}}"#,
        ] {
            let change = read(json).unwrap_or_else(|why| panic!("{json}: {why}"));
            let why = plan(&project, change).unwrap_err();
            assert!(why.to_string().starts_with("project:"), "{json}: {why}");
        }
        assert_eq!(project, book());
        // What is not a change at all is not read: a field that is not known is refused, not ignored.
        for json in [
            r#"{"do":"set","in":"p1","id":"a","x":1}"#,
            r#"{"do":"set","in":"p1","id":"a"}"#,
            r#"{"do":"remove","in":"p1","id":"a","to":{}}"#,
            r#"{"do":"shrink","in":"p1","id":"a"}"#,
            r#"{"do":"set","in":"p1","id":"a","to":{"x":1},"who":"me"}"#,
            r#"{"id":"a"}"#,
        ] {
            assert!(read(json).is_err(), "{json} was read as a change");
        }
        // An edit round-trips as JSON, with both its ways.
        let edit = plan(&project, read(r#"{"do":"set","in":"p1","id":"a","to":{"opacity":0.5}}"#).unwrap()).unwrap();
        let back: Edit = serde_json::from_str(&serde_json::to_string(&edit).unwrap()).unwrap();
        assert_eq!(back, edit);
    }

    #[test]
    fn the_document_itself_is_changed() {
        let before = book();
        let change = Change::Document { unset: Vec::new(), to: serde_json::json!({ "light": [{"color": "#00000040", "x": 2, "y": 4}], "name": "Other" }) };
        let edit = plan(&before, change).unwrap();
        assert_eq!(edit.undo.to_string(), "document: light, name");
        let mut project = before.clone();
        apply(&mut project, &edit.forward).unwrap();
        assert_eq!((project.light.len(), project.name.as_str()), (1, "Other"));
        assert_eq!(project.light[0].y, 4.0);
        apply(&mut project, &edit.undo).unwrap();
        assert_eq!(project, before);
    }

    #[test]
    fn a_history_goes_back_and_forward() {
        let before = book();
        let mut project = before.clone();
        let mut history = History::new();
        history.apply(&mut project, read(r#"{"do":"set","in":"p1","id":"a","to":{"x":11}}"#).unwrap()).unwrap();
        history.apply(&mut project, Change::Order { owner: Some("p1".into()), id: "a".into(), before: None }).unwrap();
        history.apply(&mut project, read(r#"{"do":"remove","in":"p1","id":"b"}"#).unwrap()).unwrap();
        assert_eq!(history.len(), 3);
        fn ids(project: &Project) -> Vec<&str> {
            project.pages[0].objects.iter().map(|object| object.id.as_str()).collect()
        }
        // Taken back one at a time: the removal, then the move. The setting stays.
        assert!(history.undo(&mut project).unwrap());
        assert_eq!(ids(&project), ["b", "c", "a"]);
        assert!(history.undo(&mut project).unwrap());
        assert_eq!(ids(&project), ["a", "b", "c"]);
        assert_eq!(history.len(), 1);
        // Made again, as it was.
        assert!(history.redo(&mut project).unwrap());
        assert!(history.redo(&mut project).unwrap());
        assert_eq!(ids(&project), ["c", "a"]);
        assert!(!history.redo(&mut project).unwrap());
        // Taken back altogether, and made again altogether.
        while history.undo(&mut project).unwrap() {}
        assert!(history.is_empty());
        assert_eq!(project, before);
        while history.redo(&mut project).unwrap() {}
        assert_eq!(ids(&project), ["c", "a"]);
        // A new change forgets the road not taken.
        assert!(history.undo(&mut project).unwrap());
        history.apply(&mut project, read(r#"{"do":"set","in":"p1","id":"c","to":{"y":99}}"#).unwrap()).unwrap();
        assert!(!history.redo(&mut project).unwrap());
        while history.undo(&mut project).unwrap() {}
        assert_eq!(project, before);
        // What cannot be made is not kept.
        assert!(history.apply(&mut project, read(r#"{"do":"remove","in":"p1","id":"nope"}"#).unwrap()).is_err());
        assert!(history.is_empty());
    }

    #[test]
    fn a_diff_is_what_took_one_state_to_another_and_back() {
        let before = book();
        let mut after = before.clone();
        after.pages[0].objects[1].x = 61.0;
        after.pages[0].objects[0].shadow = Some(Shadow::new("#00000040", 2.0, 4.0));
        after.pages[0].objects.push(Object::new("caption", Content::Text(crate::hybrid::model::TextContent { text: "Hi".into(), ..Default::default() })).at(0.0, 170.0, 100.0, 20.0));
        after.pages[0].objects.swap(0, 2);
        after.light.push(Shadow::soft("#00000040", 0.0, 3.0, 2.0));
        after.pages[0].safe = 4.0;
        let diff = diff(&before, &after).unwrap();
        assert_eq!(
            diff.to_string(),
            "set b in p1: x\nset a in p1: shadow\nmove c in p1 before a\nmove b in p1 before a\nadd caption to p1\ndocument: light\nbeyond objects: /pages/0/safe\n"
        );

        // Every change in order takes the first state to the second.
        let mut project = before.clone();
        for edit in &diff.edits {
            apply(&mut project, &edit.forward).unwrap();
        }
        // But for what is beyond objects: the page's safe area.
        assert_eq!(diff.elsewhere, ["/pages/0/safe"]);
        let mut aside = after.clone();
        aside.pages[0].safe = 0.0;
        assert_eq!(project, aside);
        // And every one taken back, the other way round, brings it home.
        for edit in diff.edits.iter().rev() {
            apply(&mut project, &edit.undo).unwrap();
        }
        assert_eq!(project, before);
        // The same states give the same difference, and none give none.
        assert!(super::diff(&before, &before).unwrap() == Diff::default());
    }

    #[test]
    fn a_page_or_a_group_that_came_is_beyond_objects() {
        let mut after = book();
        after.pages.push(Page::new("p2", 200.0, 200.0));
        after.pages[0].objects.push(Object::new("box", Content::Group(crate::hybrid::model::GroupContent::default())).at(0.0, 0.0, 10.0, 10.0));
        let diff = diff(&book(), &after).unwrap();
        // The group is an object, and comes as one; the page is not, and waits for itself.
        assert_eq!(diff.to_string(), "add box to p1\nbeyond objects: /p2\n");
        assert_eq!(diff.elsewhere, ["/p2"]);
    }
}
