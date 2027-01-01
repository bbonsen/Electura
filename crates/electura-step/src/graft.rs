//! A model as it is, for a STEP file of ours: its records with other numbers, so that they stand beside
//! those already there. Nothing is converted; what was a cylinder stays one.

use crate::file::File;
use crate::shape::Tree;
use electura_core::solid::step::{Graft, Root, Source};
use electura_core::solid::Placement;

/// A model whose file is to be taken over.
pub struct Original<'a> {
    file: File<'a>,
    roots: Vec<crate::shape::Root>,
}

impl<'a> Original<'a> {
    /// Fails when the file is none, or has no product in it that could become part of an assembly.
    pub fn read(text: &'a str) -> Result<Original<'a>, String> {
        let file = File::read(text)?;
        // Every record has to be one: ours would be the file that cannot be read.
        if file.records.iter().any(|r| file.get(r.0).is_none()) {
            return Err("This STEP file is damaged.".into());
        }
        let roots = Tree::of(&file).roots;
        if roots.is_empty() {
            return Err("There is no part in this STEP file.".into());
        }
        Ok(Original { file, roots })
    }
}

impl Source for Original<'_> {
    fn graft(&self, last: usize) -> Graft {
        let number = |id: u32| self.file.place(id).map(|i| last + 1 + i);
        let mut text = String::with_capacity(self.file.text.len() + self.file.records.len() * 4);
        for (i, (_, from, to)) in self.file.records.iter().enumerate() {
            text.push_str(&format!("#{}=", last + 1 + i));
            renumbered(self.file.text[*from..*to].trim(), &number, &mut text);
            text.push_str(";\n");
        }
        let roots = self.roots.iter().filter_map(|r| {
            let zero = r.zero.and_then(|(id, at)| Some((number(id)?, Placement { o: at.o, x: at.x, y: at.y })));
            Some(Root { definition: number(r.definition)?, shape: number(r.shape)?, zero })
        });
        Graft { text, last: last + self.file.records.len(), roots: roots.collect() }
    }
}

/// The text of a record with the numbers of others changed, outside of quotes. Comments and line breaks
/// are left out, and a name without a record becomes `$`.
fn renumbered(t: &str, number: &impl Fn(u32) -> Option<usize>, out: &mut String) {
    let mut rest = t;
    while let Some(i) = rest.find(['\'', '#', '/', '\n', '\r']) {
        out.push_str(&rest[..i]);
        let b = rest.as_bytes();
        let end = match b[i] {
            b'\'' => {
                let end = rest[i + 1..].find('\'').map_or(rest.len(), |e| i + e + 2);
                // A line that is broken within a text is one text.
                out.extend(rest[i..end].chars().filter(|c| !c.is_control()));
                end
            }
            b'#' => {
                let end = rest[i + 1..].find(|c: char| !c.is_ascii_digit()).map_or(rest.len(), |e| i + 1 + e);
                match rest[i + 1..end].parse().ok().and_then(number) {
                    Some(n) => out.push_str(&format!("#{n}")),
                    None => out.push('$'),
                }
                end
            }
            b'/' if b.get(i + 1) == Some(&b'*') => rest[i + 2..].find("*/").map_or(rest.len(), |e| i + e + 4),
            b'/' => {
                out.push('/');
                i + 1
            }
            _ => i + 1,
        };
        rest = &rest[end..];
    }
    out.push_str(rest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_change_outside_of_quotes_only() {
        let mut out = String::new();
        renumbered("PRODUCT('#12 it''s #3',#12,(#3,\n #99),/* #3 */.T.)", &|id| (id < 50).then_some(id as usize + 100), &mut out);
        assert_eq!(out, "PRODUCT('#12 it''s #3',#112,(#103, $),.T.)");
    }
}
