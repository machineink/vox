//! Who may make an account (ADR 0009 and 0011): the checks a *new* account passes, in one place.
//!
//! - **The age gate** (B6, site setting `age_gate`): a neutral question, birth month, asked of
//!   everyone at sign-up. Under the least age is refused **without saying why** (one message for
//!   every refusal), and a browser that was refused is remembered for a day (in a cookie named `vox_gate`, which says nothing) so changing the answer
//!   doesn't help. The least age is 13 and, per country, whatever `data/consent_ages.json` lists
//!   (the EU's 13 to 16 are the owner's to fill in after a check); the country comes from
//!   Cloudflare's `CF-IPCountry` when behind it. Only the birth *month* is kept, on the account.
//!   Age is counted conservatively: a person has reached an age from the month *after* their
//!   birthday month.
//! - **The alpha gate** (B7, `alpha_gate`): a code ([`crate::alpha`]).
//!
//! Both run where the account is made, inside the transaction that makes it, so a refused
//! sign-up leaves nothing behind. Signing in to an account that exists is never gated. For Steam
//! and Discord in the browser, which leave the page and come back, `POST /api/age/hold` checks
//! the birth month and keeps it for ten minutes in a cookie only the sign-in's return reads.

#[allow(unused_imports)]
use super::*;

/// The country standing for "behind the proxy, and it couldn't say": the strictest age applies.
const UNKNOWN: &str = "??";

/// What a new account brings with it.
#[derive(Default, Clone)]
pub(crate) struct Entry {
    /// this browser was refused by the age gate lately
    pub refused: bool,
    pub alpha: Option<String>,
    /// `YYYY-MM`
    pub birth_month: Option<String>,
    /// two-letter country code, upper case, when known
    pub country: Option<String>,
}

/// Why a new account was refused.
pub(crate) enum Refused {
    /// the alpha gate is on and no good code came
    Code,
    /// too young, or a browser refused lately: said the same way every time
    Age,
    /// no birth month, or not one that can be read: asked for again, nothing remembered
    Birth,
}

/// The least age by country (`data/consent_ages.json`). A country listed lower than the default
/// is allowed (the table is the owner's); nothing goes below 13.
#[derive(Clone, Debug, PartialEq)]
pub struct Ages {
    default: u32,
    countries: HashMap<String, u32>,
}

impl Default for Ages {
    fn default() -> Ages {
        Ages { default: 13, countries: HashMap::new() }
    }
}

impl Ages {
    /// Reads the table. Unreadable or odd: the default (13 everywhere), so nothing loosens.
    pub fn load(data: &std::path::Path) -> Ages {
        let Ok(text) = std::fs::read_to_string(data.join("consent_ages.json")) else { return Ages::default() };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return Ages::default() };
        let age = |x: &Value| x.as_u64().filter(|a| (13..=21).contains(a)).map(|a| a as u32);
        let default = v.get("default").and_then(age).unwrap_or(13);
        let countries = v
            .get("countries")
            .and_then(Value::as_object)
            .map(|m| m.iter().filter(|(k, _)| k.len() == 2 && k.bytes().all(|b| b.is_ascii_uppercase())).filter_map(|(k, a)| age(a).map(|a| (k.clone(), a))).collect())
            .unwrap_or_default();
        Ages { default, countries }
    }

    /// The least age for someone in `country` (the default when unknown or not listed).
    pub fn least(&self, country: Option<&str>) -> u32 {
        // a visitor whose country can't be told (behind the proxy, but no country: Tor, unknown) gets the strictest
        if country == Some(UNKNOWN) {
            return self.countries.values().copied().chain([self.default]).max().unwrap_or(self.default);
        }
        country.and_then(|c| self.countries.get(c)).copied().unwrap_or(self.default)
    }
}

/// A birth month as `(year, month)`, if `s` is `YYYY-MM` with a plausible year.
pub(crate) fn parse_month(s: &str) -> Option<(i64, i64)> {
    let (y, m) = s.split_once('-')?;
    if y.len() != 4 || m.len() != 2 || !y.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m): (i64, i64) = (y.parse().ok()?, m.parse().ok()?);
    ((1900..=2200).contains(&y) && (1..=12).contains(&m)).then_some((y, m))
}

/// The year and month of a Unix time (UTC).
pub(crate) fn year_month(unix: u64) -> (i64, i64) {
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = (unix / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m)
}

/// Has someone born in `birth` (`YYYY-MM`) reached `least` years at `now`? Conservative: only from
/// the month after their birthday month, so nobody is let in a few days early.
pub(crate) fn old_enough(birth: &str, least: u32, now: u64) -> bool {
    let Some((by, bm)) = parse_month(birth) else { return false };
    let (ny, nm) = year_month(now);
    (ny * 12 + nm) - (by * 12 + bm) > i64::from(least) * 12
}

/// The visitor's country from Cloudflare, when behind it.
pub(crate) fn country_of(d: &Directory, h: &HeaderMap) -> Option<String> {
    if !d.0.behind_proxy {
        return None;
    }
    let c = h.get("cf-ipcountry").and_then(|v| v.to_str().ok()).map(|v| v.trim().to_ascii_uppercase());
    // Cloudflare says XX when it doesn't know and T1 for Tor
    Some(match c {
        Some(c) if c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()) && c != "XX" => c,
        _ => UNKNOWN.to_string(),
    })
}

impl Entry {
    /// From a request that carries its answers in the body.
    pub(crate) fn from_body(d: &Directory, h: &HeaderMap, alpha: Option<String>, birth_month: Option<String>) -> Entry {
        Entry { refused: refused_before(h), alpha, birth_month, country: country_of(d, h) }
    }

    /// From the cookies a browser keeps across Steam's and Discord's round trip.
    pub(crate) fn from_cookies(d: &Directory, h: &HeaderMap) -> Entry {
        Entry { refused: refused_before(h), alpha: crate::alpha::held(h), birth_month: held_birth(h), country: country_of(d, h) }
    }
}

/// Runs the gates for a new account `account` (already inserted, in the caller's transaction).
/// Age first, so a refused age spends nothing; then the code.
pub(crate) fn admit(d: &Directory, db: &Connection, e: &Entry, account: u64) -> Result<(), Refused> {
    if d.setting_bool_in(db, "age_gate") {
        // a browser refused before stays refused, whatever it answers now
        if e.refused {
            return Err(Refused::Age);
        }
        let birth = e.birth_month.as_deref().filter(|b| parse_month(b).is_some()).ok_or(Refused::Birth)?;
        if !old_enough(birth, d.0.ages.least(e.country.as_deref()), now()) {
            return Err(Refused::Age);
        }
        db.execute("UPDATE accounts SET birth_month = ?1 WHERE id = ?2", params![birth, account as i64]).map_err(|_| Refused::Birth)?;
    }
    crate::alpha::admit(d, db, e.alpha.as_deref(), account).map_err(|_| Refused::Code)
}

/// What everyone refused is told: it doesn't say whether it was age or anything else.
pub(crate) const NO: &str = "you can't make an account here";

const BIRTH_COOKIE: &str = "vox_age";
// a name that says nothing about why
const REFUSED_COOKIE: &str = "vox_gate";

fn cookie<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let c = h.get(header::COOKIE)?.to_str().ok()?;
    c.split(';').find_map(|p| p.trim().strip_prefix(&format!("{name}=")))
}

/// The birth month held in this browser's cookie, if any.
fn held_birth(h: &HeaderMap) -> Option<String> {
    cookie(h, BIRTH_COOKIE).filter(|v| parse_month(v).is_some()).map(String::from)
}

/// Was this browser refused lately? (A refused browser is refused again whatever it answers.)
pub(crate) fn refused_before(h: &HeaderMap) -> bool {
    cookie(h, REFUSED_COOKIE).is_some()
}

/// The `Set-Cookie` value that remembers a refusal for a day.
pub(crate) fn refusal_cookie(d: &Directory) -> HeaderValue {
    let secure = if d.0.secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{REFUSED_COOKIE}=1; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400{secure}")).unwrap_or_else(|_| HeaderValue::from_static("vox_gate=1; Path=/"))
}

/// The `Set-Cookie` values that clear what was held for a sign-in.
pub(crate) fn clear_held() -> [HeaderValue; 2] {
    [
        HeaderValue::from_static("vox_alpha=; Path=/auth; HttpOnly; SameSite=Lax; Max-Age=0"),
        HeaderValue::from_static("vox_age=; Path=/auth; HttpOnly; SameSite=Lax; Max-Age=0"),
    ]
}

#[derive(Deserialize)]
pub(super) struct HoldAge {
    birth_month: String,
}

/// `POST /api/age/hold {birth_month}`: for Steam and Discord sign-in, which leave the page and
/// come back. Old enough: the month is kept for ten minutes in a cookie only the sign-in's return
/// reads. Too young (or a browser refused before): the same refusal as everywhere, remembered.
pub(super) async fn hold(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, Json(b): Json<HoldAge>) -> Res<Response> {
    json_only(&h)?;
    // the cutoff can't be probed with a browser that ignores the cookie
    if d.tried_up_to(&format!("age:{}", d.visitor(addr, &h)), 20) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    if parse_month(&b.birth_month).is_none() {
        return Err(bad("enter your birth month"));
    }
    let no = || {
        ([(header::SET_COOKIE, refusal_cookie(&d))], (StatusCode::FORBIDDEN, Json(json!({ "error": NO })))).into_response()
    };
    if refused_before(&h) || !d.setting_bool("age_gate") {
        // with the gate off there is nothing to hold: the page goes on to sign in
        return Ok(if refused_before(&h) { no() } else { Json(json!({ "held": false })).into_response() });
    }
    let country = country_of(&d, &h);
    if !old_enough(&b.birth_month, d.0.ages.least(country.as_deref()), now()) {
        return Ok(no());
    }
    let secure = if d.0.secure { "; Secure" } else { "" };
    let cookie = HeaderValue::from_str(&format!("{BIRTH_COOKIE}={}; Path=/auth; HttpOnly; SameSite=Lax; Max-Age=600{secure}", b.birth_month)).map_err(|_| bad("that isn't a month"))?;
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "held": true }))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-08 12:00 UTC
    const NOW: u64 = 1_796_731_200;

    #[test]
    fn civil_dates_from_unix_time() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(951_782_400), (2000, 2)); // 2000-02-29
        assert_eq!(year_month(NOW), (2026, 12));
        assert_eq!(year_month(1_709_251_200), (2024, 3)); // 2024-03-01
        assert_eq!(year_month(1_709_164_799), (2024, 2)); // 2024-02-29 23:59:59
    }

    #[test]
    fn months_parse_strictly() {
        assert_eq!(parse_month("2010-05"), Some((2010, 5)));
        for bad in ["", "2010-5", "10-05", "2010-13", "2010-00", "2010/05", "abcd-ef", "2010-05-01", "1800-01", " 2010-05"] {
            assert_eq!(parse_month(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn age_is_counted_from_the_month_after_the_birthday_month() {
        // 13 at NOW (2026-12): born 2013-11 or earlier
        assert!(old_enough("2013-11", 13, NOW));
        assert!(!old_enough("2013-12", 13, NOW), "the birthday month itself isn't enough");
        assert!(!old_enough("2014-01", 13, NOW));
        assert!(old_enough("1990-01", 13, NOW));
        // a higher least age
        assert!(old_enough("2010-11", 16, NOW));
        assert!(!old_enough("2010-12", 16, NOW));
        assert!(old_enough("2010-12", 16, NOW + 62 * 86400), "two months on");
        // nonsense is never old enough
        assert!(!old_enough("soon", 13, NOW));
        assert!(!old_enough("2030-01", 13, NOW), "born in the future");
    }

    #[test]
    fn the_table_reads_leniently_and_never_loosens() {
        let dir = std::env::temp_dir().join(format!("vox-ages-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |s: &str| std::fs::write(dir.join("consent_ages.json"), s).unwrap();
        write(r#"{"default": 13, "countries": {"DE": 16, "fr": 15, "ZZ": 3, "XX": 99, "NL": "sixteen"}}"#);
        let a = Ages::load(&dir);
        assert_eq!((a.least(Some("DE")), a.least(Some("FR")), a.least(Some("ZZ")), a.least(Some("XX")), a.least(Some("NL")), a.least(None)), (16, 13, 13, 13, 13, 13));
        write("not json");
        assert_eq!(Ages::load(&dir), Ages::default());
        // an age under 13 as the default is ignored
        write(r#"{"default": 9}"#);
        assert_eq!(Ages::load(&dir).least(None), 13);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Ages::load(&dir), Ages::default(), "no file");
    }
}
