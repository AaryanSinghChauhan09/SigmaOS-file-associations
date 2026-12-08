#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-file-associations — MIME type registry and file associations.
//!
//! Parses `mimeapps.list` (freedesktop association spec), resolves the
//! default application per MIME type, and manages added/removed
//! association lists. Std-only.

use std::collections::BTreeMap;
use std::fmt;

/// Parsed `mimeapps.list` association store.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MimeApps {
    /// mime → ordered desktop-entry ids (default first)
    defaults: BTreeMap<String, Vec<String>>,
    /// mime → added associations (non-default)
    added: BTreeMap<String, Vec<String>>,
    /// mime → removed associations
    removed: BTreeMap<String, Vec<String>>,
}

/// Association errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssociationError {
    Malformed(String),
}

impl fmt::Display for AssociationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(m) => write!(f, "malformed mimeapps.list: {m}"),
        }
    }
}

impl std::error::Error for AssociationError {}

fn parse_list(v: &str) -> Vec<String> {
    v.split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

impl MimeApps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse `mimeapps.list` content.
    pub fn parse(text: &str) -> Result<Self, AssociationError> {
        let mut m = Self::new();
        let mut group = "";
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                group = match line {
                    "[Default Applications]" => "default",
                    "[Added Associations]" => "added",
                    "[Removed Associations]" => "removed",
                    other => {
                        return Err(AssociationError::Malformed(format!(
                            "unknown group {other}"
                        )))
                    }
                };
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| AssociationError::Malformed(line.to_string()))?;
            let key = k.trim().to_string();
            let ids = parse_list(v);
            let map = match group {
                "default" => &mut m.defaults,
                "added" => &mut m.added,
                "removed" => &mut m.removed,
                _ => return Err(AssociationError::Malformed("key outside group".into())),
            };
            // Spec: first id is default; rest are fallbacks.
            map.insert(key, ids);
        }
        Ok(m)
    }

    /// Default app id for a MIME type.
    pub fn default_app(&self, mime: &str) -> Option<&str> {
        self.defaults
            .get(mime)
            .and_then(|v| v.first())
            .map(String::as_str)
    }

    /// All candidate apps for a MIME type: default, then added, minus removed.
    pub fn candidates(&self, mime: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(v) = self.defaults.get(mime) {
            out.extend(v.iter().cloned());
        }
        if let Some(v) = self.added.get(mime) {
            out.extend(v.iter().cloned());
        }
        if let Some(rem) = self.removed.get(mime) {
            out.retain(|id| !rem.contains(id));
        }
        out.dedup();
        out
    }

    /// Set the default app for a MIME type (replaces list, keeps rest as fallbacks).
    pub fn set_default(&mut self, mime: &str, app_id: &str) {
        let mut v = vec![app_id.to_string()];
        if let Some(old) = self.defaults.get(mime) {
            for id in old.iter().skip(1) {
                if id != app_id && !v.contains(id) {
                    v.push(id.clone());
                }
            }
        }
        self.defaults.insert(mime.to_string(), v);
    }

    /// Add an association (non-default).
    pub fn add_association(&mut self, mime: &str, app_id: &str) {
        let v = self.added.entry(mime.to_string()).or_default();
        if !v.contains(&app_id.to_string()) {
            v.push(app_id.to_string());
        }
    }

    /// Remove an association everywhere.
    pub fn remove_association(&mut self, mime: &str, app_id: &str) {
        for map in [&mut self.defaults, &mut self.added] {
            if let Some(v) = map.get_mut(mime) {
                v.retain(|id| id != app_id);
            }
        }
        self.removed
            .entry(mime.to_string())
            .or_default()
            .push(app_id.to_string());
    }

    /// Serialize back to mimeapps.list format.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        if !self.defaults.is_empty() {
            out.push_str("[Default Applications]\n");
            for (k, v) in &self.defaults {
                out.push_str(&format!("{k}={}\n", v.join(";")));
            }
        }
        if !self.added.is_empty() {
            out.push_str("\n[Added Associations]\n");
            for (k, v) in &self.added {
                out.push_str(&format!("{k}={}\n", v.join(";")));
            }
        }
        if !self.removed.is_empty() {
            out.push_str("\n[Removed Associations]\n");
            for (k, v) in &self.removed {
                out.push_str(&format!("{k}={}\n", v.join(";")));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# comment\n[Default Applications]\ntext/html=firefox.desktop;chromium.desktop;\nimage/png=gimp.desktop;\n\n[Added Associations]\ntext/html=lynx.desktop;\n\n[Removed Associations]\ntext/html=chromium.desktop;\n";

    #[test]
    fn arrange_act_assert_parse_and_resolve() {
        // Arrange / Act
        let m = MimeApps::parse(SAMPLE).unwrap();
        // Assert
        assert_eq!(m.default_app("text/html"), Some("firefox.desktop"));
        let c = m.candidates("text/html");
        assert_eq!(c, vec!["firefox.desktop", "lynx.desktop"]); // chromium removed
        assert_eq!(m.candidates("image/png"), vec!["gimp.desktop"]);
    }

    #[test]
    fn set_default_and_roundtrip() {
        // Arrange
        let mut m = MimeApps::new();
        // Act
        m.set_default("application/pdf", "okular.desktop");
        m.add_association("application/pdf", "evince.desktop");
        m.remove_association("application/pdf", "evince.desktop");
        let text = m.encode();
        let back = MimeApps::parse(&text).unwrap();
        // Assert
        assert_eq!(back.default_app("application/pdf"), Some("okular.desktop"));
        assert_eq!(back.candidates("application/pdf"), vec!["okular.desktop"]);
    }

    #[test]
    fn malformed_input_rejected() {
        // Arrange / Act / Assert
        assert!(MimeApps::parse("[Bogus Group]\nx=y\n").is_err());
        assert!(MimeApps::parse("text/html=firefox\n").is_err()); // key outside group
        assert!(MimeApps::parse("[Default Applications]\nbadline\n").is_err());
    }
}
