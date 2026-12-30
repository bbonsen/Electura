//! The copper of zones.
//!
//! A zone in the project is an outline with a net; how much copper it gets follows from everything
//! else on the board. [`pour`] computes it, so that the check, the ratsnest, the fabrication files
//! and the analysis all see the same copper. The result is never stored in the project.
//!
//! For now a zone is solid copper over its whole outline. Package A1 cuts it back around other nets
//! behind the same function.

use crate::model::{Id, Project};
use serde::Serialize;

/// The copper of one zone.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PouredZone {
    /// Id of the zone.
    pub zone: Id,
    pub net: String,
    /// Index into [`crate::Stackup::copper`].
    pub layer: usize,
    /// Separate pieces of copper; they do not touch each other.
    pub areas: Vec<Area>,
}

/// One connected piece of copper: everything inside `outline` that is in none of the `holes`.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub outline: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 2]>>,
}

/// The copper of every zone of the board, in the order of the zones. A zone that ends up without
/// copper is listed with no areas.
pub fn pour(project: &Project) -> Vec<PouredZone> {
    let zones = project.board.iter().flat_map(|b| &b.zones);
    zones
        .map(|z| PouredZone {
            zone: z.id.clone(),
            net: z.net.clone(),
            layer: z.layer,
            areas: if z.outline.len() < 3 { Vec::new() } else { vec![Area { outline: z.outline.clone(), holes: Vec::new() }] },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Board, Zone};

    #[test]
    fn every_zone_is_listed_with_its_copper() {
        let mut project = Project::new("Pour");
        assert!(pour(&project).is_empty(), "no board, no copper");
        let square = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let zone = |id: &str, layer, outline: &[[f64; 2]]| Zone { id: id.into(), net: "GND".into(), layer, outline: outline.to_vec(), ..Default::default() };
        project.board = Some(Board { zones: vec![zone("z1", 1, &square), zone("z2", 0, &square[..2])], ..Default::default() });
        let poured = pour(&project);
        assert_eq!(poured.len(), 2);
        assert_eq!((poured[0].zone.as_str(), poured[0].net.as_str(), poured[0].layer), ("z1", "GND", 1));
        assert_eq!(poured[0].areas, [Area { outline: square, holes: vec![] }]);
        assert!(poured[1].areas.is_empty(), "a zone of two corners has no copper");
    }
}
