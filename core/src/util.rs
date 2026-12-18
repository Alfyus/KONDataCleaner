pub fn shorten(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() || *c == ' ').collect();
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

pub fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

pub fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

pub fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

pub fn human_bytes(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}

/// Seconds since the Unix epoch → `2024-05-17 14:03 UTC`.
pub fn format_unix(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

// Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// `+38.0832+013.5994+012.000/` → `38.0832, 13.5994`
pub fn iso6709(s: &str) -> Option<String> {
    let s = s.trim_end_matches('/');
    let split = s[1..].find(['+', '-'])? + 1;
    let lat: f64 = s[..split].parse().ok()?;
    let rest = &s[split..];
    let end = rest[1..].find(['+', '-']).map(|i| i + 1).unwrap_or(rest.len());
    let lon: f64 = rest[..end].parse().ok()?;
    Some(format!("{lat:.5}, {lon:.5}"))
}

pub fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|&c| {
            if big_endian {
                u16::from_be_bytes(c)
            } else {
                u16::from_le_bytes(c)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

pub fn latin1(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| b as char)
        .collect::<String>()
        .trim_end_matches('\0')
        .to_string()
}

/// Find `key` in an XML document, either as an attribute (`key="v"`) or as an
/// element. Nested elements, like the `rdf:li` lists XMP uses, are flattened.
pub fn xml_value(xml: &str, key: &str) -> Option<String> {
    let attr = format!("{key}=\"");
    if let Some(i) = xml.find(&attr) {
        let rest = &xml[i + attr.len()..];
        let v = unescape(&rest[..rest.find('"')?]);
        return (!v.trim().is_empty()).then_some(v);
    }

    let open = format!("<{key}");
    let close = format!("</{key}>");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open) {
        let after = &xml[from + i + open.len()..];
        from += i + open.len();
        if !after.starts_with(['>', ' ', '\n', '\t', '\r']) {
            continue;
        }
        let gt = after.find('>')?;
        if after[..gt].ends_with('/') {
            continue;
        }
        let body = &after[gt + 1..];
        let inner = &body[..body.find(&close)?];
        let text = text_nodes(inner).join(", ");
        return (!text.is_empty()).then_some(text);
    }
    None
}

fn text_nodes(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    loop {
        let (text, next) = match rest.find('<') {
            Some(i) => (&rest[..i], rest[i..].find('>').map(|j| &rest[i + j + 1..])),
            None => (rest, None),
        };
        let t = unescape(text.trim());
        if !t.is_empty() {
            out.push(t);
        }
        match next {
            Some(n) => rest = n,
            None => break,
        }
    }
    out
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(format_unix(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_unix(1_715_954_580), "2024-05-17 14:03 UTC");
    }

    #[test]
    fn xml() {
        let x = r#"<a xmp:CreatorTool="Lightroom"><dc:creator><rdf:Seq><rdf:li>Ann &amp; Bo</rdf:li></rdf:Seq></dc:creator><dc:creatorX>no</dc:creatorX></a>"#;
        assert_eq!(xml_value(x, "xmp:CreatorTool").unwrap(), "Lightroom");
        assert_eq!(xml_value(x, "dc:creator").unwrap(), "Ann & Bo");
        assert_eq!(xml_value("<cp:x/><cp:x>1</cp:x>", "cp:x").unwrap(), "1");
    }

    #[test]
    fn location() {
        assert_eq!(iso6709("+38.0832+013.5994/").unwrap(), "38.08320, 13.59940");
        assert_eq!(
            iso6709("-33.8688+151.2093+058.000/").unwrap(),
            "-33.86880, 151.20930"
        );
    }
}
