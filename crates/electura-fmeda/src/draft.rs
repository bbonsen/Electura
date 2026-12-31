//! Filling in and changing the FMEDA: what can be proposed from the parts list, and what a person
//! decides for several parts at once.

use crate::classes::{class, source, Class, PASSIVE_THING};
use crate::classify::classify;
use electura_core::netlist::{netlist, Component};
use electura_core::safety::*;
use electura_core::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The entry of a component: under the source of any of its units.
pub fn entry<'a>(safety: &'a Safety, component: &Component) -> Option<(String, &'a SafetyPart)> {
    component.sources().into_iter().find_map(|s| safety.parts.get(&s).map(|p| (s, p)))
}

/// Components that belong in the table: real ones that are fitted.
pub fn fitted(components: &[Component]) -> impl Iterator<Item = &Component> {
    components.iter().filter(|c| !c.dnp && !c.reference.starts_with('#'))
}

pub fn identity(component: &Component) -> PartIdentity {
    PartIdentity { value: component.value.clone(), mpn: component.props.get("mpn").cloned().unwrap_or_default(), footprint: component.footprint.clone() }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DraftOptions {
    /// Only these references; all when left out.
    pub refs: Option<Vec<String>>,
    /// Make them this kind of component.
    pub class: Option<String>,
    /// Propose again what has an entry already. What was judged stays with failure modes of the
    /// same name.
    pub again: bool,
    /// Look up the rates from the handbook again, after a change of the mission.
    pub refresh: bool,
    /// Drop entries whose part is gone.
    pub tidy: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Drafted {
    /// References with a new or renewed entry.
    pub filled: Vec<String>,
    /// References of which the kind is not clear: they need numbers from elsewhere.
    pub unknown: Vec<String>,
    pub removed: usize,
}

fn propose(part: &mut SafetyPart, class: &Class, mission: &Mission) {
    let before = std::mem::take(&mut part.modes);
    part.class = class.id.to_string();
    part.rate = if class.id == PASSIVE_THING { Some(0.0) } else { class.rate(mission) };
    part.basis = RateBasis::Handbook;
    part.source = source(class);
    part.modes = class
        .modes
        .iter()
        .map(|(name, share)| {
            let effects = before.iter().find(|m| m.name == *name).map(|m| m.effects.clone()).unwrap_or_default();
            FailureMode { name: name.to_string(), share: *share, effects }
        })
        .collect();
}

/// The references asked for, each of which must exist.
fn wanted<'a>(components: &'a [Component], refs: &Option<Vec<String>>) -> Result<Vec<&'a Component>, String> {
    let Some(refs) = refs else { return Ok(fitted(components).collect()) };
    refs.iter().map(|r| fitted(components).find(|c| c.reference == *r).ok_or_else(|| format!("there is no fitted part {r}"))).collect()
}

/// Make entries for the parts that have none.
pub fn draft(project: &mut Project, options: &DraftOptions) -> Result<Drafted, String> {
    let components = netlist(project).components;
    let given = options.class.as_deref().map(|id| class(id).ok_or_else(|| format!("there is no kind of component '{id}'"))).transpose()?;
    let mut safety = project.safety.take().unwrap_or_default();
    let mut out = Drafted::default();
    let result = (|| {
        for c in wanted(&components, &options.refs)? {
            let old = entry(&safety, c);
            if old.is_some() && !options.again && given.is_none() {
                continue;
            }
            let class = given.or_else(|| class(classify(c, project.symbols.get(&c.symbol)))).ok_or("unknown class")?;
            let key = old.map_or_else(|| c.sources().remove(0), |(key, _)| key);
            let part = safety.parts.entry(key).or_default();
            propose(part, class, &safety.mission);
            part.checked = identity(c);
            if part.rate.is_none() || (part.modes.is_empty() && class.id != PASSIVE_THING) {
                out.unknown.push(c.reference.clone());
            }
            out.filled.push(c.reference.clone());
        }
        if options.refresh {
            for part in safety.parts.values_mut().filter(|p| p.basis == RateBasis::Handbook) {
                if let Some(rate) = class(&part.class).and_then(|c| c.rate(&safety.mission)) {
                    part.rate = Some(rate);
                }
            }
        }
        if options.tidy {
            // Not fitted is not gone: another configuration may fit it.
            let there: BTreeSet<String> = components.iter().flat_map(Component::sources).collect();
            let before = safety.parts.len();
            safety.parts.retain(|source, _| there.contains(source));
            out.removed = before - safety.parts.len();
        }
        Ok(())
    })();
    project.safety = Some(safety);
    result.map(|()| out)
}

/// What some failure modes do to a goal.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Judgement {
    pub refs: Vec<String>,
    pub goal: String,
    /// Only the failure mode of this name; all when left out.
    #[serde(default)]
    pub mode: Option<String>,
    /// `null` takes the judgement back.
    pub kind: Option<EffectKind>,
    #[serde(default)]
    pub mechanism: Option<String>,
    #[serde(default)]
    pub reported_by: Option<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub suggested: bool,
}

/// Returns how many failure modes were judged.
pub fn judge(project: &mut Project, judgement: &Judgement) -> Result<usize, String> {
    let components = netlist(project).components;
    let safety = project.safety.as_mut().ok_or("the project has no FMEDA yet: start with fmeda.draft")?;
    if !safety.goals.iter().any(|g| g.id == judgement.goal) {
        return Err(format!("there is no goal '{}'", judgement.goal));
    }
    for id in [&judgement.mechanism, &judgement.reported_by].into_iter().flatten() {
        if !safety.mechanisms.iter().any(|m| m.id == *id) {
            return Err(format!("there is no mechanism '{id}'"));
        }
    }
    let mut count = 0;
    for c in wanted(&components, &Some(judgement.refs.clone()))? {
        let (key, _) = entry(safety, c).ok_or_else(|| format!("{} has no entry yet: start with fmeda.draft", c.reference))?;
        let part = safety.parts.get_mut(&key).ok_or("entry")?;
        for mode in part.modes.iter_mut().filter(|m| judgement.mode.as_ref().is_none_or(|name| m.name == *name)) {
            match judgement.kind {
                None => {
                    mode.effects.remove(&judgement.goal);
                }
                Some(kind) => {
                    // A mechanism matters only for what can do harm.
                    let harmful = matches!(kind, EffectKind::Violates | EffectKind::Contributes);
                    let of = |id: &Option<String>| id.clone().filter(|_| harmful);
                    let effect = FailureEffect {
                        kind,
                        mechanism: of(&judgement.mechanism),
                        reported_by: of(&judgement.reported_by),
                        note: judgement.note.clone(),
                        suggested: judgement.suggested,
                    };
                    mode.effects.insert(judgement.goal.clone(), effect);
                }
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err("no failure mode fits".into());
    }
    Ok(count)
}

/// A person has looked at these parts after a change, and their entries still hold.
pub fn confirm(project: &mut Project, refs: &[String]) -> Result<(), String> {
    let components = netlist(project).components;
    let safety = project.safety.as_mut().ok_or("the project has no FMEDA yet")?;
    for c in wanted(&components, &Some(refs.to_vec()))? {
        let (key, _) = entry(safety, c).ok_or_else(|| format!("{} has no entry yet", c.reference))?;
        safety.parts.get_mut(&key).ok_or("entry")?.checked = identity(c);
    }
    Ok(())
}
