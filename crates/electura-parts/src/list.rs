//! A price list of the user's own: offers from anywhere, as CSV.
//!
//! The first line names the columns, in any order: `mpn` or `number`, `quantity` and `price` have to be
//! there; `currency`, `supplier`, `manufacturer`, `minimum`, `multiple`, `stock`, `date` and `page` may.
//! A part with several price steps has a line for each.

use crate::part::{plain, Found, PriceStep};
use crate::source::{name_of, LIST};

/// What each column may be called.
const COLUMNS: &[(&str, &[&str])] = &[
    ("mpn", &["mpn", "part number", "manufacturer part number"]),
    ("number", &["number", "order number", "supplier number", "sku"]),
    ("quantity", &["quantity", "qty", "from"]),
    ("price", &["price", "unit price"]),
    ("currency", &["currency"]),
    ("supplier", &["supplier", "seller"]),
    ("manufacturer", &["manufacturer"]),
    ("minimum", &["minimum", "moq", "min"]),
    ("multiple", &["multiple", "mult"]),
    ("stock", &["stock", "in stock"]),
    ("date", &["date"]),
    ("page", &["page", "link", "url"]),
];

/// Cells of a CSV file, separated by commas or, where the first line has more of them, semicolons.
pub(crate) fn rows(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().next().unwrap_or("");
    let comma = if head.matches(';').count() > head.matches(',').count() { ';' } else { ',' };
    let (mut out, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '"' if quoted && letters.peek() == Some(&'"') => cell.extend(letters.next()),
            '"' => quoted = !quoted,
            c if c == comma && !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    row.push(cell);
    out.push(row);
    out.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    (out, comma)
}

/// A cell as it is written to a CSV file.
pub(crate) fn quoted(text: &str) -> String {
    if text.contains([',', ';', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

/// Read a price list. `date` is when it is read, for lines without one.
pub fn read(text: &str, date: &str) -> Result<Vec<Found>, String> {
    let (rows, comma) = rows(text);
    let head: Vec<String> = rows.first().ok_or("The price list is empty.")?.iter().map(|c| c.trim().to_lowercase()).collect();
    let at = |field: &str| COLUMNS.iter().find(|c| c.0 == field).and_then(|c| head.iter().position(|h| c.1.contains(&h.as_str())));
    if (at("mpn").is_none() && at("number").is_none()) || at("quantity").is_none() || at("price").is_none() {
        return Err("The first line has to name the columns: mpn or number, quantity and price, and as you like currency, supplier, manufacturer, minimum, multiple, stock, date and page.".into());
    }
    let mut out: Vec<Found> = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(1) {
        let cell = |field: &str| at(field).and_then(|c| row.get(c)).map(|c| c.trim().to_string()).unwrap_or_default();
        let line = i + 1;
        let whole = |field: &str| -> Result<Option<u64>, String> {
            let c = cell(field);
            if c.is_empty() { Ok(None) } else { c.parse().map(Some).map_err(|_| format!("Line {line}: {field} is '{c}', which is not a whole number.")) }
        };
        let written = cell("price");
        // With semicolons between the cells, the comma is the decimal sign.
        let number = if comma == ';' { written.replace(',', ".") } else { written.clone() };
        let price: f64 = number.parse().ok().filter(|p: &f64| p.is_finite() && *p > 0.0).ok_or_else(|| format!("Line {line}: the price is '{written}', which is not an amount. Leave out the currency sign."))?;
        let currency = cell("currency").to_uppercase();
        let currency = if at("currency").is_none() { "USD".to_string() } else { currency };
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(format!("Line {line}: the currency is '{currency}'. Write it with three letters, such as EUR."));
        }
        let step = PriceStep { quantity: whole("quantity")?.unwrap_or(1).max(1), price };
        let supplier = cell("supplier");
        let found = Found {
            source: LIST.into(),
            seller: if supplier.is_empty() { name_of(LIST).into() } else { supplier },
            number: cell("number"),
            mpn: cell("mpn"),
            manufacturer: cell("manufacturer"),
            stock: whole("stock")?,
            currency,
            minimum: whole("minimum")?,
            multiple: whole("multiple")?,
            page: cell("page"),
            date: Some(cell("date")).filter(|d| !d.is_empty()).unwrap_or_else(|| date.into()),
            prices: vec![step],
            ..Found::default()
        };
        if found.mpn.is_empty() && found.number.is_empty() {
            return Err(format!("Line {line} has no part number."));
        }
        let same = |o: &&mut Found| plain(&o.mpn) == plain(&found.mpn) && plain(&o.number) == plain(&found.number) && o.seller == found.seller && o.currency == found.currency;
        match out.iter_mut().find(same) {
            Some(o) => {
                o.prices.push(step);
                o.minimum = o.minimum.or(found.minimum);
                o.multiple = o.multiple.or(found.multiple);
                o.stock = o.stock.or(found.stock);
            }
            None => out.push(found),
        }
    }
    Ok(out.into_iter().map(Found::tidy).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_with_steps_and_quotes() {
        let list = read("Supplier,MPN,Qty,Price,Currency,MOQ\nShop,\"RC, 10K\",1,0.02,eur,\nShop,\"RC, 10K\",100,0.01,EUR,5\nOther,X1,1,3,EUR,\n", "2026-12-31").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].mpn.as_str(), list[0].prices.len(), list[0].minimum, list[0].date.as_str()), ("RC, 10K", 2, Some(5), "2026-12-31"));
        assert_eq!(list[1].seller, "Other");
    }

    #[test]
    fn a_list_from_a_program_that_writes_commas_in_numbers() {
        let list = read("\u{feff}mpn;from;price;currency\r\nA1;10;1,25;EUR\r\n", "").unwrap();
        assert_eq!(list[0].prices, [PriceStep { quantity: 10, price: 1.25 }]);
    }

    #[test]
    fn what_is_wrong_is_said_with_its_line() {
        assert!(read("a,b\n1,2", "").unwrap_err().contains("name the columns"));
        assert!(read("mpn,quantity,price\nA,1,$2", "").unwrap_err().starts_with("Line 2"));
        assert!(read("mpn,quantity,price,currency\nA,1,2,€", "").unwrap_err().contains("three letters"));
        assert!(read("mpn,quantity,price\n,1,2", "").unwrap_err().contains("no part number"));
    }
}
