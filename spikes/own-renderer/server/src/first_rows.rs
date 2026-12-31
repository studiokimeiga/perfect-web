//! **A program's first rows** (ADR-0456, L7's G2): what a deployment's tables
//! begin with, from the file it names (`PW_TABLES_FIRST_ROWS`), inserted once in a
//! database's life. That is the first start that names a file, whatever readers
//! have written by then.
//!
//! The file is a JSON list of `{"into": <table>, "row": {..}}`, in order. Each
//! goes in by its table's own insert, held to all it is held to, in one
//! transaction with the record that they were (`seed_once`): a store whose last
//! row was deleted stays empty when its host starts again. They are the
//! deployment's, never a request's.

use crate::data::DataLayer;
use crate::{tables, tables_pg};
use pw_host::tables::Manifest;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// The setting that names the file.
pub(crate) const SETTING: &str = "PW_TABLES_FIRST_ROWS";

/// One row, and the table it goes into.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct First {
    into: String,
    row: Value,
}

/// **The rows of a deployment's file**, read whole before anything is opened.
#[derive(Debug)]
pub(crate) struct FirstRows {
    rows: Vec<First>,
}

impl FirstRows {
    /// The file the environment names, or none.
    pub(crate) fn from_env() -> Result<Option<FirstRows>, String> {
        match crate::production::environment(SETTING) {
            Some(path) => FirstRows::at(Path::new(&path)).map(Some),
            None => Ok(None),
        }
    }

    pub(crate) fn at(path: &Path) -> Result<FirstRows, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("{SETTING}: {}: {e}", path.display()))?;
        FirstRows::read(&text).map_err(|e| format!("{SETTING}: {}: {e}", path.display()))
    }

    pub(crate) fn read(text: &str) -> Result<FirstRows, String> {
        let rows: Vec<First> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if rows.is_empty() {
            return Err("it holds no row".into());
        }
        Ok(FirstRows { rows })
    }

    /// **Each row beside its table's insert**, as `tables` declares it: a
    /// table the program does not declare is refused, named.
    fn inserts<'a>(&'a self, tables: &'a Manifest) -> Result<Vec<(&'a str, Value)>, String> {
        self.rows
            .iter()
            .map(|first| match tables.insert_of(&first.into) {
                Some(insert) => Ok((insert, first.row.clone())),
                None => Err(format!(
                    "{SETTING}: the program declares no table `{}`",
                    first.into
                )),
            })
            .collect()
    }

    /// **Into a database's tables, once**: false where they went in before.
    /// `seed` is the adapter's own `seed_once`.
    /// `why` says what refused them, in words that hold no row: the one a first row
    /// meets may be a reader's, and what is said is logged.
    pub(crate) fn put<E>(
        &self,
        tables: &Manifest,
        seed: impl FnOnce(&[(&str, Value)]) -> Result<bool, E>,
        why: impl FnOnce(E) -> String,
    ) -> Result<bool, String> {
        seed(&self.inserts(tables)?).map_err(|e| format!("{SETTING}: {}", why(e)))
    }
}

/// **The layer of the tables the build in `build` declares**, on `database`
/// or else in memory, holding `first` before it is served. None where it
/// declares none, which first rows are refused for.
pub(crate) fn layer(
    build: &Path,
    database: Option<&tables_pg::Database>,
    first: Option<&FirstRows>,
) -> Result<Option<Arc<dyn DataLayer>>, String> {
    let layer: Option<Arc<dyn DataLayer>> = match (database, first) {
        (Some(database), _) => match tables_pg::TablesPg::for_build(build, database)? {
            Some(layer) => {
                if let Some(first) = first {
                    layer.first_rows(first)?;
                }
                Some(Arc::new(layer))
            }
            None => None,
        },
        (None, Some(first)) => match tables::TablesLayer::for_build(build)? {
            Some(layer) => {
                layer.first_rows(first)?;
                Some(Arc::new(layer))
            }
            None => None,
        },
        // In memory and with nothing in them, the server makes its own.
        (None, None) => return Ok(None),
    };
    if layer.is_none() && first.is_some() {
        return Err(format!("{SETTING}: the program declares no tables"));
    }
    Ok(layer)
}
