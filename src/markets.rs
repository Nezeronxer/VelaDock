use crate::feeds::ticker;

// Search is local. The quote service only receives the symbols the user picks.
const STOCKS: &[(&str, &str)] = &[
    ("AAPL", "Apple"),
    ("MSFT", "Microsoft"),
    ("NVDA", "Nvidia"),
    ("GOOGL", "Alphabet · Google"),
    ("AMZN", "Amazon"),
    ("META", "Meta Platforms"),
    ("TSLA", "Tesla"),
    ("AMD", "Advanced Micro Devices"),
    ("INTC", "Intel"),
    ("NFLX", "Netflix"),
    ("ORCL", "Oracle"),
    ("AVGO", "Broadcom"),
    ("ADBE", "Adobe"),
    ("CRM", "Salesforce"),
    ("ASML", "ASML"),
    ("ARM", "Arm Holdings"),
    ("MU", "Micron"),
    ("UBER", "Uber"),
    ("ABNB", "Airbnb"),
    ("SOFI", "SoFi"),
    ("SHOP", "Shopify"),
    ("SPOT", "Spotify"),
    ("COIN", "Coinbase"),
    ("HOOD", "Robinhood"),
    ("DIS", "Disney"),
    ("NKE", "Nike"),
    ("SBUX", "Starbucks"),
    ("KO", "Coca-Cola"),
    ("PEP", "PepsiCo"),
    ("JPM", "JPMorgan Chase"),
    ("V", "Visa"),
    ("MA", "Mastercard"),
    ("BRK-B", "Berkshire Hathaway"),
    ("WMT", "Walmart"),
    ("COST", "Costco"),
    ("MCD", "McDonald's"),
    ("TM", "Toyota"),
    ("NVO", "Novo Nordisk"),
    ("TSM", "TSMC"),
    ("PLTR", "Palantir"),
    ("SPY", "S&P 500 ETF"),
    ("QQQ", "Nasdaq 100 ETF"),
];

pub fn symbols(list: &str) -> Vec<&str> {
    let mut picked = Vec::new();
    for s in list.split(',').map(str::trim).filter(|s| ticker(s)) {
        if !picked.iter().any(|t: &&str| t.eq_ignore_ascii_case(s)) {
            picked.push(s);
        }
        if picked.len() == 5 {
            break;
        }
    }
    picked
}

pub fn choices<'a>(query: &'a str, selected: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    let mut stocks = STOCKS.to_vec();
    for &t in selected {
        if !stocks.iter().any(|(s, _)| t.eq_ignore_ascii_case(s)) {
            stocks.push((t, ""));
        }
    }
    let query = query.trim();
    if query.is_empty() {
        stocks.sort_by_key(|(s, _)| {
            selected
                .iter()
                .position(|t| t.eq_ignore_ascii_case(s))
                .unwrap_or(usize::MAX)
        });
    } else {
        let term = query.to_ascii_lowercase();
        stocks.retain(|(s, name)| {
            s.to_ascii_lowercase().contains(&term) || name.to_ascii_lowercase().contains(&term)
        });
        if ticker(query) && !stocks.iter().any(|(s, _)| s.eq_ignore_ascii_case(query)) {
            stocks.push((query, "Свой тикер"));
        }
    }
    stocks
}

pub fn toggle(list: &str, symbol: &str, single: bool) -> Option<String> {
    let s = symbol.trim();
    if !ticker(s) {
        return None;
    }
    if single {
        return Some(s.to_ascii_uppercase());
    }
    let mut picked = symbols(list);
    if let Some(i) = picked.iter().position(|t| t.eq_ignore_ascii_case(s)) {
        picked.remove(i);
    } else if picked.len() < 5 {
        picked.push(s);
    } else {
        return None;
    }
    Some(picked.join(",").to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn by_name_ticker_and_custom_symbol() {
        let five = "NKE,SBUX,KO,JPM,SPOT";
        assert_eq!(choices("Starb", &[])[0].0, "SBUX");
        assert_eq!(
            &choices("", &["NKE", "MSFT"])[..2],
            &[("NKE", "Nike"), ("MSFT", "Microsoft")]
        );
        assert_eq!(choices("brk-b", &[]).len(), 1);
        assert_eq!(toggle(five, "X", false), None);
        assert_eq!(
            toggle(five, "nke", false).as_deref(),
            Some("SBUX,KO,JPM,SPOT")
        );
        assert_eq!(toggle(five, "rds.a", true).as_deref(), Some("RDS.A"));
        assert_eq!(toggle("AAPL", "X?url=1", false), None);
        assert_eq!(
            symbols("aapl, AAPL,MSFT,,,NVDA,T,S,X"),
            ["aapl", "MSFT", "NVDA", "T", "S"]
        );
        assert!(choices("", &["RDS.A"]).iter().any(|(s, _)| *s == "RDS.A"));
    }
}
