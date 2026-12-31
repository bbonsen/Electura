//! A part as a supplier offers it, the same for every source.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::source::{name_of, NUMBER_PROPS};

/// The price of one piece when at least `quantity` are bought.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct PriceStep {
    pub quantity: u64,
    pub price: f64,
}

/// What a supplier has for sale. Fields the source says nothing about are empty; nothing is filled in
/// by guessing.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    /// Id of the source it was found with, see [`crate::SOURCES`].
    pub source: String,
    /// Who sells it. For most sources that is the source itself.
    pub seller: String,
    /// The number to order it by.
    pub number: String,
    pub mpn: String,
    pub manufacturer: String,
    pub description: String,
    /// Package or case, in the words of the source.
    pub package: String,
    /// How it is packed: cut tape, reel, tube.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub packaging: String,
    pub stock: Option<u64>,
    /// ISO 4217 code of the currency of `prices`.
    pub currency: String,
    /// By rising quantity.
    pub prices: Vec<PriceStep>,
    /// Smallest quantity that can be ordered.
    pub minimum: Option<u64>,
    /// Ordered in multiples of this.
    pub multiple: Option<u64>,
    pub datasheet: String,
    /// Page of the part with the seller.
    pub page: String,
    /// Active, not for new designs, obsolete, ... in the words of the source.
    pub lifecycle: String,
    /// What to know about it before ordering, in words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// JLCPCB assembles it without the fee for an extended part.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub basic: bool,
    /// When the source gave this answer, as the host tells it.
    pub date: String,
}

impl Found {
    /// Put the price steps in order, and take out what cannot be a step and what is no web address:
    /// links from a reply are for a person to click.
    pub(crate) fn tidy(mut self) -> Found {
        self.prices.retain(|s| s.price.is_finite() && s.price > 0.0);
        self.prices.sort_by(|a, b| a.quantity.cmp(&b.quantity).then(a.price.total_cmp(&b.price)));
        self.prices.dedup_by_key(|s| s.quantity);
        if self.currency.is_empty() {
            self.prices.clear();
        }
        for link in [&mut self.datasheet, &mut self.page] {
            if link.starts_with("//") {
                link.insert_str(0, "https:");
            }
            let web = ["https://", "http://"].iter().any(|s| link.to_ascii_lowercase().starts_with(s));
            if !web || link.contains(|c: char| c.is_whitespace() || c.is_control()) {
                link.clear();
            }
        }
        self
    }

    /// What a part in a design gets when it is this one: the properties that say what to buy.
    pub fn props(&self) -> BTreeMap<String, String> {
        let number = NUMBER_PROPS.iter().find(|p| **p == self.source || same_seller(name_of(p), &self.seller));
        [(Some("mpn"), &self.mpn), (Some("manufacturer"), &self.manufacturer), (Some("datasheet"), &self.datasheet), (number.copied(), &self.number)]
            .into_iter()
            .filter_map(|(k, v)| Some((k?.to_string(), v.clone())).filter(|(_, v)| !v.is_empty()))
            .collect()
    }
}

/// "DigiKey" and "Digi-Key" are one shop.
pub(crate) fn same_seller(a: &str, b: &str) -> bool {
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    letters(a) == letters(b)
}

/// Part numbers are the same when they differ only in capitals and spaces. A dash can make another part.
pub(crate) fn plain(number: &str) -> String {
    number.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_uppercase).collect()
}

/// Could these be two names of one manufacturer? True when either is not known.
pub(crate) fn same_maker(a: &str, b: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        let clean: String = s.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect();
        clean.split_whitespace().map(str::to_string).collect()
    };
    let (a, b) = (words(a), words(b));
    let initials = |w: &[String]| w.iter().filter_map(|x| x.chars().next()).collect::<String>();
    let short = |a: &[String], b: &[String]| a.len() == 1 && b.len() > 1 && initials(b).starts_with(&a[0]);
    // "ST" is STMicroelectronics.
    let begins = |a: &[String], b: &[String]| a.len() == 1 && a[0].len() >= 2 && b[0].starts_with(&a[0]);
    a.is_empty() || b.is_empty() || begins(&a, &b) || begins(&b, &a) || a[0] == b[0] || short(&a, &b) || short(&b, &a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makers_go_by_several_names() {
        for (a, b) in [("Texas Instruments", "TI"), ("onsemi", "ONSEMI / Fairchild"), ("YAGEO", "Yageo Corporation"), ("", "Murata"), ("ST", "STMicroelectronics")] {
            assert!(same_maker(a, b) && same_maker(b, a), "{a} {b}");
        }
        assert!(!same_maker("Texas Instruments", "STMicroelectronics"));
        assert!(!same_maker("Murata", "TDK"));
    }

    #[test]
    fn a_dash_can_make_another_part() {
        assert_eq!(plain("lm 317t"), "LM317T");
        assert_ne!(plain("LM317-T"), plain("LM317T"));
    }
}
