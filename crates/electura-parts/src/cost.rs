//! What the parts of a design cost, for a number of boards.
//!
//! * Only what is fitted counts; parts with the same part number are bought together.
//! * The smallest quantity, multiples and price steps of the offer count. Where a larger quantity
//!   costs less altogether, that one is taken, and the line says so.
//! * Amounts are per currency and are never converted or added up across currencies.
//! * What has no price is listed and never counts as free.
//! * Not in it: postage, tax, customs, the board and its assembly.

use std::collections::{BTreeMap, BTreeSet};

use electura_core::bom;
use electura_core::netlist::{natural_cmp, Netlist};
use serde::{Deserialize, Serialize};

use crate::part::{plain, same_maker, same_seller, Found};
use crate::source::{may_keep, name_of, NUMBER_PROPS};

/// One thing to buy: all fitted components with the same part number, or the same value and footprint
/// where they have none.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    /// The first of `refs`; names the line in [`Options::choose`].
    pub key: String,
    pub refs: Vec<String>,
    /// Per board.
    pub qty: u64,
    pub value: String,
    pub footprint: String,
    pub mpn: String,
    pub manufacturer: String,
    /// Order numbers the parts have, by source.
    pub numbers: BTreeMap<String, String>,
}

/// What a design needs. The netlist is that of the configuration.
pub fn needs(netlist: &Netlist) -> Vec<Need> {
    let mut lines: BTreeMap<Vec<String>, Need> = BTreeMap::new();
    for c in netlist.components.iter().filter(|c| !c.dnp && !c.reference.starts_with('#')) {
        let prop = |k: &str| c.props.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
        let numbers: BTreeMap<String, String> = NUMBER_PROPS.iter().map(|k| (k.to_string(), prop(k))).filter(|(_, n)| !n.is_empty()).collect();
        let (mpn, manufacturer) = (prop("mpn"), prop("manufacturer"));
        let same: Vec<String> = if mpn.is_empty() && numbers.is_empty() {
            vec![String::new(), c.value.clone(), c.footprint.clone()]
        } else {
            [plain(&mpn), plain(&manufacturer)].into_iter().chain(NUMBER_PROPS.iter().map(|k| numbers.get(*k).map_or_else(String::new, |n| plain(n)))).collect()
        };
        let line = lines.entry(same).or_insert_with(|| Need { value: c.value.clone(), footprint: c.footprint.clone(), mpn, manufacturer, numbers, ..Need::default() });
        line.refs.push(c.reference.clone());
    }
    // The same part, with an order number on some of its components only, is bought together.
    let mut out: Vec<Need> = Vec::new();
    for mut l in lines.into_values() {
        let agree = |o: &Need| l.numbers.iter().all(|(k, n)| o.numbers.get(k).is_none_or(|m| plain(m) == plain(n)));
        let same = out.iter_mut().find(|o| !l.mpn.is_empty() && plain(&o.mpn) == plain(&l.mpn) && same_maker(&o.manufacturer, &l.manufacturer) && agree(o));
        match same {
            None => out.push(l),
            Some(o) => {
                o.refs.append(&mut l.refs);
                o.numbers.append(&mut l.numbers);
                if o.manufacturer.is_empty() {
                    o.manufacturer = l.manufacturer;
                }
            }
        }
    }
    let mut lines = out;
    for l in &mut lines {
        l.refs.sort_by(|a, b| natural_cmp(a, b));
        l.key = l.refs[0].clone();
        l.qty = l.refs.len() as u64;
    }
    lines.sort_by(|a, b| natural_cmp(&a.key, &b.key));
    lines
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// How many boards to buy for; one when left out.
    pub boards: Option<u64>,
    /// Take offers in this currency where there are any. Left out: the one most lines have offers in.
    pub currency: Option<String>,
    /// Buy a line from this offer ([`Choice::id`]) instead of the cheapest, by [`Need::key`].
    pub choose: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Priced,
    /// There is a price, but not enough in stock. Counts in the total.
    Short,
    /// Found, but nobody says what it costs.
    NoPrice,
    /// Has a part number, but no source has an offer for it.
    NotFound,
    /// Has no part number to look for.
    NoNumber,
}

/// Why more is bought than needed.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum More {
    /// The smallest quantity or the multiple of the offer.
    Pack,
    /// The larger quantity costs less than the smaller one.
    Cheaper,
}

/// One way to buy a line.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    pub source: String,
    pub seller: String,
    pub number: String,
    pub mpn: String,
    pub manufacturer: String,
    pub packaging: String,
    pub stock: Option<u64>,
    pub lifecycle: String,
    pub page: String,
    /// When the price was given.
    pub date: String,
    pub currency: String,
    pub buy: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub more: Option<More>,
    /// Of one piece at this quantity.
    pub price: f64,
    /// To the cent, as on an invoice.
    pub total: f64,
    /// Fewer in stock than bought.
    pub short: bool,
    pub notes: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    #[serde(flatten)]
    pub need: Need,
    /// For all boards.
    pub needed: u64,
    pub state: State,
    pub buy: Option<Choice>,
    /// All offers with a price, the best first.
    pub offers: Vec<Choice>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Total {
    pub currency: String,
    pub total: f64,
    pub per_board: f64,
    pub lines: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub boards: u64,
    /// The currency offers were preferred in; empty when nothing has a price.
    pub currency: String,
    /// The currencies there are offers in.
    pub currencies: Vec<String>,
    pub lines: Vec<Line>,
    /// One per currency. Never add these up.
    pub totals: Vec<Total>,
    /// Lines that are in no total.
    pub unpriced: usize,
    /// Lines in a total that cannot be bought in full today.
    pub short: usize,
    /// Every source used, with the dates of its oldest and newest price.
    pub sources: Vec<(String, String, String)>,
}

/// To the cent, half a cent up. The small addition is for halves that a binary number just misses.
fn cents(amount: f64) -> f64 {
    (amount * 100.0 * (1.0 + 4.0 * f64::EPSILON)).round() / 100.0
}

/// The cheapest way to get `needed` pieces of an offer: how many to buy, at which price, and why more.
fn purchase(offer: &Found, needed: u64) -> Option<(u64, f64, Option<More>)> {
    let first = offer.prices.first()?.quantity;
    let least = offer.minimum.unwrap_or(1).max(first).max(1);
    let multiple = offer.multiple.unwrap_or(1).max(1);
    let up = |q: u64| q.max(least).div_ceil(multiple).saturating_mul(multiple);
    let price = |q: u64| offer.prices.iter().rev().find(|s| s.quantity <= q).map(|s| s.price);
    let base = up(needed);
    let enough = |q: u64| offer.stock.is_none_or(|s| q <= s || base > s);
    let mut best = (base, price(base)?);
    for q in offer.prices.iter().map(|s| up(s.quantity)).filter(|q| *q > base && enough(*q)) {
        let p = price(q)?;
        if cents(q as f64 * p) < cents(best.0 as f64 * best.1) {
            best = (q, p);
        }
    }
    let more = if best.0 > base { Some(More::Cheaper) } else { (base > needed).then_some(More::Pack) };
    Some((best.0, best.1, more))
}

/// The offers that are for this line. The order number of the source counts first, else the
/// manufacturer's part number.
fn matching<'a>(need: &Need, offers: &'a [Found]) -> Vec<&'a Found> {
    // An aggregator lists the numbers of the sellers.
    let number = |o: &Found| need.numbers.iter().find(| (source, _)| **source == o.source || same_seller(name_of(source), &o.seller)).map(|(_, n)| plain(n));
    let exact = |o: &&Found| number(o).is_some_and(|n| n == plain(&o.number));
    let settled: BTreeSet<(&str, &str)> = offers.iter().filter(exact).map(|o| (o.source.as_str(), o.seller.as_str())).collect();
    let mpn = plain(&need.mpn);
    let by_name = |o: &&Found| !mpn.is_empty() && mpn == plain(&o.mpn) && !settled.contains(&(o.source.as_str(), o.seller.as_str()));
    offers.iter().filter(|o| exact(o) || by_name(o)).collect()
}

fn choice(need: &Need, offer: &Found, needed: u64) -> Option<Choice> {
    let (buy, price, more) = purchase(offer, needed)?;
    let mut notes = offer.notes.clone();
    if !need.mpn.is_empty() && !offer.mpn.is_empty() && plain(&need.mpn) != plain(&offer.mpn) {
        notes.push(format!("{} is {} there, and {} in the design.", offer.number, offer.mpn, need.mpn));
    } else if !same_maker(&need.manufacturer, &offer.manufacturer) {
        notes.push(format!("Made by {} there, and by {} in the design.", offer.manufacturer, need.manufacturer));
    }
    Some(Choice {
        id: format!("{}|{}|{}", offer.source, offer.seller, offer.number),
        source: offer.source.clone(),
        seller: offer.seller.clone(),
        number: offer.number.clone(),
        mpn: offer.mpn.clone(),
        manufacturer: offer.manufacturer.clone(),
        packaging: offer.packaging.clone(),
        stock: offer.stock,
        lifecycle: offer.lifecycle.clone(),
        page: offer.page.clone(),
        date: offer.date.clone(),
        currency: offer.currency.clone(),
        buy,
        more,
        price,
        total: cents(buy as f64 * price),
        short: offer.stock.is_some_and(|s| s < buy),
        notes,
    })
}

/// Work out what the parts cost with these offers.
pub fn cost(needs: Vec<Need>, offers: &[Found], options: &Options) -> Report {
    let boards = options.boards.unwrap_or(1).max(1);
    let mut lines: Vec<Line> = needs
        .into_iter()
        .map(|need| {
            let needed = need.qty.saturating_mul(boards);
            let found = matching(&need, offers);
            let state = match () {
                () if need.mpn.is_empty() && need.numbers.is_empty() => State::NoNumber,
                () if found.is_empty() => State::NotFound,
                () => State::NoPrice,
            };
            let offers = found.into_iter().filter_map(|o| choice(&need, o, needed)).collect();
            Line { need, needed, state, buy: None, offers }
        })
        .collect();

    // In how many lines each currency occurs.
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for line in &lines {
        for currency in line.offers.iter().map(|o| &o.currency).collect::<BTreeSet<_>>() {
            *counts.entry(currency.clone()).or_default() += 1;
        }
    }
    let most = || counts.iter().rev().max_by_key(|c| c.1).map(|c| c.0.clone()).unwrap_or_default();
    let currency = options.currency.clone().filter(|c| !c.is_empty()).unwrap_or_else(most);

    let mut dates: BTreeMap<String, (String, String)> = BTreeMap::new();
    for line in &mut lines {
        // What can be had first, then the currency, then the amount; amounts of two other currencies are not compared.
        line.offers.sort_by(|a, b| {
            let rank = |c: &Choice| (c.short, c.currency != currency, c.currency.clone());
            rank(a).cmp(&rank(b)).then(a.total.total_cmp(&b.total)).then(a.buy.cmp(&b.buy)).then_with(|| a.id.cmp(&b.id))
        });
        let wanted = options.choose.get(&line.need.key).and_then(|id| line.offers.iter().find(|o| o.id == *id));
        let Some(buy) = wanted.or(line.offers.first()).cloned() else { continue };
        line.state = if buy.short { State::Short } else { State::Priced };
        let seen = dates.entry(buy.source.clone()).or_insert_with(|| (buy.date.clone(), buy.date.clone()));
        *seen = (seen.0.clone().min(buy.date.clone()), seen.1.clone().max(buy.date.clone()));
        line.buy = Some(buy);
    }
    Report {
        boards,
        currency,
        currencies: counts.into_keys().collect(),
        totals: totals(lines.iter().filter_map(|l| l.buy.as_ref()), boards),
        unpriced: lines.iter().filter(|l| l.buy.is_none()).count(),
        short: lines.iter().filter(|l| l.state == State::Short).count(),
        sources: dates.into_iter().map(|(s, (from, to))| (name_of(&s).to_string(), from, to)).collect(),
        lines,
    }
}

impl State {
    pub fn text(self) -> &'static str {
        match self {
            State::Priced => "",
            State::Short => "Not enough in stock",
            State::NoPrice => "No price",
            State::NotFound => "Not found",
            State::NoNumber => "No part number",
        }
    }
}

/// The report as CSV: a line per part, then the totals. Prices and stock of a source that does not allow
/// them to be stored are left out, and so are they from the totals.
pub fn csv(report: &Report) -> String {
    let titles = [
        "References", "Per board", "Needed", "Buy", "Value", "Footprint", "Manufacturer", "MPN", "Supplier", "Order number", "Unit price", "Total", "Currency", "In stock",
        "Status", "Price from", "Price of", "Link", "Notes",
    ];
    let row = |l: &Line| -> Vec<String> {
        let n = &l.need;
        let b = l.buy.as_ref();
        let of = |f: fn(&Choice) -> String| b.map(f).unwrap_or_default();
        let kept = |f: fn(&Choice) -> String| b.filter(|b| may_keep(&b.source)).map(f).unwrap_or_default();
        let or = |own: &str, theirs: fn(&Choice) -> String| if own.is_empty() { of(theirs) } else { own.to_string() };
        let secret = b.filter(|b| !may_keep(&b.source)).map(|b| format!("Its prices are not in this file: the terms of {} seem not to allow storing them.", name_of(&b.source)));
        vec![
            n.refs.join(" "),
            n.qty.to_string(),
            l.needed.to_string(),
            kept(|b| b.buy.to_string()),
            n.value.clone(),
            bom::footprint_name(&n.footprint).to_string(),
            or(&n.manufacturer, |b| b.manufacturer.clone()),
            or(&n.mpn, |b| b.mpn.clone()),
            of(|b| b.seller.clone()),
            of(|b| b.number.clone()),
            kept(|b| b.price.to_string()),
            kept(|b| format!("{:.2}", b.total)),
            kept(|b| b.currency.clone()),
            kept(|b| b.stock.map(|s| s.to_string()).unwrap_or_default()),
            if secret.is_some() { String::new() } else { l.state.text().to_string() },
            of(|b| name_of(&b.source).to_string()),
            kept(|b| b.date.clone()),
            of(|b| b.page.clone()),
            secret.unwrap_or_else(|| of(|b| b.notes.join(" "))),
        ]
    };
    let foot = |text: String, total: Option<&Total>| {
        let mut line = vec![String::new(); titles.len()];
        line[0] = text;
        if let Some(t) = total {
            line[11] = format!("{:.2}", t.total);
            line[12].clone_from(&t.currency);
        }
        line
    };
    let boards = if report.boards == 1 { "1 board".to_string() } else { format!("{} boards", report.boards) };
    let mut lines = vec![titles.map(str::to_string).to_vec()];
    lines.extend(report.lines.iter().map(row));
    lines.extend(totals(report.lines.iter().filter_map(|l| l.buy.as_ref()).filter(|b| may_keep(&b.source)), report.boards).iter().map(|t| foot(format!("Total for {boards}"), Some(t))));
    let kept_out: BTreeSet<&str> = report.lines.iter().filter_map(|l| l.buy.as_ref()).filter(|b| !may_keep(&b.source)).map(|b| name_of(&b.source)).collect();
    if !kept_out.is_empty() {
        lines.push(foot(format!("Not in the total: what comes from {}", kept_out.into_iter().collect::<Vec<_>>().join(" and ")), None));
    }
    if report.unpriced > 0 {
        lines.push(foot(format!("Not in the total: {} without a price", report.unpriced), None));
    }
    bom::csv(lines.into_iter().map(|l| l.into_iter().map(harmless).collect()))
}

/// Text from a reply must not become a formula in a spreadsheet.
fn harmless(cell: String) -> String {
    if cell.starts_with(['=', '@', '\t', '\r']) || (cell.starts_with(['+', '-']) && cell.parse::<f64>().is_err()) { format!("'{cell}") } else { cell }
}

/// One total per currency.
fn totals<'a>(bought: impl Iterator<Item = &'a Choice>, boards: u64) -> Vec<Total> {
    let mut sums: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for b in bought {
        let sum = sums.entry(&b.currency).or_default();
        *sum = (sum.0 + b.total, sum.1 + 1);
    }
    sums.into_iter().map(|(currency, (total, lines))| Total { currency: currency.into(), total: cents(total), per_board: cents(total / boards as f64), lines }).collect()
}
