use crate::{Result, config};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml::Value;
use toml_edit::{DocumentMut, Item, TableLike};

pub struct Document {
    path: PathBuf,
    source: Option<String>,
    pub values: Value,
}

fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl Document {
    pub fn reload(&self) -> Result<Self> {
        Self::open(self.path.clone())
    }

    pub fn open(path: PathBuf) -> Result<Self> {
        let source = read(&path)?;
        let text = source.as_deref().unwrap_or(config::DEFAULT);
        config::parse(text)?;
        let values = config::merged(text)?;
        Ok(Self {
            path,
            source,
            values,
        })
    }

    pub fn save(&mut self, values: Value) -> Result<()> {
        let original = self.source.as_deref().unwrap_or(config::DEFAULT);
        let mut doc = original
            .trim_start_matches('\u{feff}')
            .parse::<DocumentMut>()?;
        let updated = toml::to_string(&values)?.parse::<DocumentMut>()?;
        patch(
            doc.as_table_mut(),
            &self.values,
            &values,
            updated.as_table(),
        )?;
        let mut text = doc.to_string();
        if original.starts_with('\u{feff}') {
            text.insert(0, '\u{feff}');
        }
        if original.contains("\r\n") {
            text = text.replace('\n', "\r\n");
        }
        config::parse(&text)?;
        if config::merged(&text)? != values {
            return Err(
                "Could not preserve the settings in this TOML file. No changes were written."
                    .into(),
            );
        }
        let parent = self.path.parent().ok_or("Missing settings directory")?;
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        if read(&self.path)? != self.source {
            return Err("The file changed on disk. Reload before saving.".into());
        }
        temp.persist(&self.path)?;
        self.source = Some(text);
        self.values = values;
        Ok(())
    }
}

// Compare effective values, but edit only explicit changes in the user's file.
// In particular, an omitted shortcut should keep inheriting its default.
fn patch(
    dest: &mut dyn TableLike,
    before: &Value,
    after: &Value,
    updated: &dyn TableLike,
) -> Result<()> {
    let before = before.as_table().ok_or("Expected a settings table")?;
    let after = after.as_table().ok_or("Expected a settings table")?;
    for key in before.keys().filter(|k| !after.contains_key(*k)) {
        dest.remove(key);
    }
    for (key, value) in after {
        if before.get(key) == Some(value) {
            continue;
        }
        let new = updated.get(key).ok_or("Missing setting")?;
        if let Some(table) = new.as_table_like() {
            if !dest.contains_key(key) {
                dest.insert(key, Item::Table(Default::default()));
            }
            let target = dest
                .get_mut(key)
                .and_then(Item::as_table_like_mut)
                .ok_or("Expected a table")?;
            patch(target, &before[key], value, table)?;
        } else {
            let name = if key == "master_count" && dest.contains_key("count") {
                "count"
            } else {
                key
            };
            let mut replacement = new.clone();
            if let Some(rows) = replacement.as_array_of_tables_mut() {
                // Carry comments and formatting with existing rows, even when
                // a new rule is inserted before them or their order changes.
                let old = dest.get(key).and_then(Item::as_array_of_tables);
                let mut available: Vec<_> = old.into_iter().flatten().enumerate().collect();
                for (i, row) in rows.iter_mut().enumerate() {
                    let same = |index: usize| before[key][index] == value[i];
                    let found = available
                        .iter()
                        .position(|&(index, _)| same(index))
                        .or_else(|| {
                            available.iter().position(|&(index, _)| {
                                index == i
                                    && !value.as_array().unwrap().contains(&before[key][index])
                            })
                        });
                    if let Some(found) = found {
                        let (index, original) = available.remove(found);
                        let mut edited = original.clone();
                        patch(&mut edited, &before[key][index], &value[i], row)?;
                        *row = edited;
                    }
                    row.set_position(None);
                }
            }
            if key == "ignore_apps"
                && let Some(names) = replacement.as_array_mut()
                && !names.is_empty()
            {
                for name in names.iter_mut() {
                    name.decor_mut().set_prefix("\n    ");
                }
                names.set_trailing_comma(true);
                names.set_trailing("\n");
            }
            if let Some(old) = dest.get(name).and_then(Item::as_value)
                && let Some(v) = replacement.as_value_mut()
            {
                *v.decor_mut() = old.decor().clone();
            }
            if let Some(entry) = dest.get_mut(name) {
                *entry = replacement;
            } else {
                dest.insert(name, replacement);
            }
        }
    }
    Ok(())
}
