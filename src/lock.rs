//! `.tehas/jigs/lock.toml`: what each output was rendered from, written by
//! the program only. It tells a hand edit from a spec change: a file whose
//! hash is the lock's was not touched since the last apply.

use serde::{Deserialize, Serialize};

use crate::repo::{Kind, Repo};
use crate::util::{read_opt, write};
use crate::{Fail, fail};

pub const LOCK: &str = ".tehas/jigs/lock.toml";
const HEADER: &str = "# Written by tehas-jig apply and new. Do not edit.\n\n";

#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    #[serde(default, rename = "output")]
    pub outputs: Vec<Entry>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    pub jig: String,
    pub version: String,
    pub spec: String,
    pub sha256: String,
}

impl Lock {
    pub fn read(repo: &Repo) -> Result<Lock, Fail> {
        match read_opt(&repo.path(LOCK))? {
            None => Ok(Lock::default()),
            Some(t) => toml::from_str(&t).map_err(|e| fail(format!("{LOCK}: {e}"))),
        }
    }

    pub fn get(&self, path: &str) -> Option<&Entry> {
        self.outputs.iter().find(|e| e.path == path)
    }

    pub fn text(&self) -> Result<String, Fail> {
        let mut sorted = self.outputs.clone();
        sorted.sort_by(|a, b| a.path.cmp(&b.path));
        let body =
            toml::to_string(&Lock { outputs: sorted }).map_err(|e| fail(format!("{LOCK}: {e}")))?;
        Ok(format!("{HEADER}{body}"))
    }

    pub fn write(&self, repo: &Repo) -> Result<(), Fail> {
        write(&repo.path(LOCK), &self.text()?)
    }
}
