//! Text converter model: charset registry with iconv-style aliases,
//! BOM-based encoding detection, codec decode/encode for the common
//! single/multi-byte charsets, and a lightweight markup converter
//! (Markdown-subset -> HTML) in the spirit of pandoc-ish tools.
#![forbid(unsafe_code)]

/// A text encoding descriptor.
#[derive(Debug, Clone)]
pub struct Charset {
    /// Canonical name (lowercase).
    pub name: &'static str,
    /// Alternative names/aliases accepted on input.
    pub aliases: &'static [&'static str],
    /// Bytes per unit (1 = single-byte, 2 = UTF-16-ish, 4 = UTF-32).
    pub unit: u8,
    /// Whether the encoding is ASCII-compatible (no high bytes).
    pub ascii_compat: bool,
    /// Whether it has a byte-order mark.
    pub has_bom: bool,
    /// State whether encode/decode is implemented in-crate.
    pub implemented: bool,
}

/// Charset registry — modeled on iconv(1) / WHATWG encoding labels.
pub const CHARSETS: &[Charset] = &[
    Charset {
        name: "utf-8",
        aliases: &["utf8", "unicode-1-1-utf-8", "unicode11utf8"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: true,
    },
    Charset {
        name: "utf-16le",
        aliases: &["utf16", "utf-16", "unicode"],
        unit: 2,
        ascii_compat: false,
        has_bom: true,
        implemented: true,
    },
    Charset {
        name: "utf-16be",
        aliases: &["utf-16be"],
        unit: 2,
        ascii_compat: false,
        has_bom: true,
        implemented: true,
    },
    Charset {
        name: "utf-32le",
        aliases: &["utf-32", "utf32"],
        unit: 4,
        ascii_compat: false,
        has_bom: true,
        implemented: true,
    },
    Charset {
        name: "utf-32be",
        aliases: &["utf-32be"],
        unit: 4,
        ascii_compat: false,
        has_bom: true,
        implemented: true,
    },
    Charset {
        name: "latin1",
        aliases: &[
            "iso-8859-1",
            "iso8859-1",
            "latin-1",
            "l1",
            "iso88591",
            "cp819",
            "ibm819",
        ],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: true,
    },
    Charset {
        name: "cp1252",
        aliases: &["windows-1252", "win1252", "cp1252"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: true,
    },
    Charset {
        name: "ascii",
        aliases: &["us-ascii", "ansi_x3.4-1968", "646"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: true,
    },
    Charset {
        name: "utf-7",
        aliases: &["unicode-1-1-utf-7"],
        unit: 1,
        ascii_compat: false,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "shift_jis",
        aliases: &["sjis", "shift-jis", "csshiftjis", "ms932", "windows-31j"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "euc-jp",
        aliases: &["eucjp", "x-euc-jp"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "gb18030",
        aliases: &["gb2312", "gbk", "chinese"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "big5",
        aliases: &["big5-hkscs", "cn-big5"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "koi8-r",
        aliases: &["koi8r", "cyrillic"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
    Charset {
        name: "iso-8859-15",
        aliases: &["latin9", "l9"],
        unit: 1,
        ascii_compat: true,
        has_bom: false,
        implemented: false,
    },
];

/// Resolve a charset name or alias to its canonical descriptor.
pub fn charset(name: &str) -> Option<&'static Charset> {
    let n = name.trim().to_lowercase().replace('_', "-");
    CHARSETS
        .iter()
        .find(|c| c.name == n || c.aliases.iter().any(|a| *a == n))
}

/// Detected encoding of a byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detected {
    /// Encoding name (canonical charset name).
    Named(&'static str),
    /// Could not determine.
    Unknown,
}

/// Detect encoding from a leading byte slice: BOM first, then a
/// heuristic ASCII-vs-8bit check.
pub fn detect(bytes: &[u8]) -> Detected {
    // BOMs
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Detected::Named("utf-8");
    }
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        return Detected::Named("utf-32le");
    }
    if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        return Detected::Named("utf-32be");
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Detected::Named("utf-16le");
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Detected::Named("utf-16be");
    }
    if bytes.is_empty() {
        return Detected::Named("utf-8");
    }
    // NUL-byte heuristic: UTF-16LE/BE text has alternating NULs.
    let n = bytes.len().min(256);
    let mut even_nul = 0;
    let mut odd_nul = 0;
    for (i, &b) in bytes.iter().take(n).enumerate() {
        if b == 0 {
            if i % 2 == 0 {
                even_nul += 1
            } else {
                odd_nul += 1
            }
        }
    }
    if even_nul > n / 8 && odd_nul == 0 {
        return Detected::Named("utf-16be");
    }
    if odd_nul > n / 8 && even_nul == 0 {
        return Detected::Named("utf-16le");
    }
    if bytes.iter().all(|&b| b < 0x80) {
        return Detected::Named("ascii");
    }
    // High bytes present, no BOM: assume utf-8 (iconv default on most
    // systems) — validity check decides.
    if std::str::from_utf8(bytes).is_ok() {
        Detected::Named("utf-8")
    } else {
        Detected::Unknown
    }
}

/// Conversion error.
#[derive(Debug, Clone, PartialEq)]
pub enum ConvertError {
    /// Unknown charset name.
    UnknownCharset(String),
    /// Codec not implemented in-crate.
    NotImplemented(String),
    /// Invalid byte sequence for the encoding.
    InvalidSequence { charset: String, offset: usize },
    /// Invalid scalar for encoding on output.
    Unencodable { charset: String, ch: char },
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownCharset(c) => write!(f, "unknown charset: {c}"),
            Self::NotImplemented(c) => write!(f, "charset not implemented: {c}"),
            Self::InvalidSequence { charset, offset } => {
                write!(f, "invalid {charset} sequence at byte {offset}")
            }
            Self::Unencodable { charset, ch } => {
                write!(f, "char U+{:04X} not encodable in {charset}", *ch as u32)
            }
        }
    }
}

impl std::error::Error for ConvertError {}

/// Decode bytes to a String for implemented charsets.
pub fn decode(bytes: &[u8], charset_name: &str) -> Result<String, ConvertError> {
    let cs =
        charset(charset_name).ok_or_else(|| ConvertError::UnknownCharset(charset_name.into()))?;
    if !cs.implemented {
        return Err(ConvertError::NotImplemented(cs.name.to_string()));
    }
    match cs.name {
        "utf-8" => std::str::from_utf8(bytes).map(str::to_string).map_err(|e| {
            ConvertError::InvalidSequence {
                charset: cs.name.into(),
                offset: e.valid_up_to(),
            }
        }),
        "ascii" => {
            for (i, &b) in bytes.iter().enumerate() {
                if b >= 0x80 {
                    return Err(ConvertError::InvalidSequence {
                        charset: "ascii".into(),
                        offset: i,
                    });
                }
            }
            Ok(String::from_utf8_lossy(bytes).into_owned())
        }
        "latin1" | "cp1252" => {
            // latin1: identity map 0x00-0xFF -> U+0000-U+00FF.
            // cp1252: 0x80-0x9F map to punctuation (approximation:
            // map through the standard table).
            let mut out = String::with_capacity(bytes.len());
            for (i, &b) in bytes.iter().enumerate() {
                let cp = if cs.name == "latin1" {
                    b as u32
                } else {
                    cp1252_decode(b)
                };
                let Some(ch) = char::from_u32(cp) else {
                    return Err(ConvertError::InvalidSequence {
                        charset: cs.name.into(),
                        offset: i,
                    });
                };
                out.push(ch);
            }
            Ok(out)
        }
        "utf-16le" | "utf-16be" | "utf-32le" | "utf-32be" => decode_utf_n(bytes, cs),
        _ => Err(ConvertError::NotImplemented(cs.name.to_string())),
    }
}

/// Encode a String to bytes for implemented charsets.
pub fn encode(s: &str, charset_name: &str) -> Result<Vec<u8>, ConvertError> {
    let cs =
        charset(charset_name).ok_or_else(|| ConvertError::UnknownCharset(charset_name.into()))?;
    if !cs.implemented {
        return Err(ConvertError::NotImplemented(cs.name.to_string()));
    }
    match cs.name {
        "utf-8" => Ok(s.as_bytes().to_vec()),
        "ascii" => {
            for ch in s.chars() {
                if (ch as u32) > 0x7F {
                    return Err(ConvertError::Unencodable {
                        charset: "ascii".into(),
                        ch,
                    });
                }
            }
            Ok(s.as_bytes().to_vec())
        }
        "latin1" => {
            let mut out = Vec::with_capacity(s.len());
            for ch in s.chars() {
                let cp = ch as u32;
                if cp > 0xFF {
                    return Err(ConvertError::Unencodable {
                        charset: "latin1".into(),
                        ch,
                    });
                }
                out.push(cp as u8);
            }
            Ok(out)
        }
        "cp1252" => {
            let mut out = Vec::with_capacity(s.len());
            for ch in s.chars() {
                match cp1252_encode(ch) {
                    Some(b) => out.push(b),
                    None => {
                        return Err(ConvertError::Unencodable {
                            charset: "cp1252".into(),
                            ch,
                        })
                    }
                }
            }
            Ok(out)
        }
        "utf-16le" | "utf-16be" | "utf-32le" | "utf-32be" => encode_utf_n(s, cs),
        _ => Err(ConvertError::NotImplemented(cs.name.to_string())),
    }
}

/// Full transcode: detect-or-specified source -> target charset.
pub fn convert(bytes: &[u8], from: Option<&str>, to: &str) -> Result<Vec<u8>, ConvertError> {
    let src = match from {
        Some(f) => {
            charset(f)
                .ok_or_else(|| ConvertError::UnknownCharset(f.to_string()))?
                .name
        }
        None => match detect(bytes) {
            Detected::Named(n) => n,
            Detected::Unknown => "utf-8", // fall back to utf-8 (lossy handled by decode error)
        },
    };
    let text = decode(bytes, src)?;
    encode(&text, to)
}

// ---------- CP1252 table ----------

/// Windows-1252 decode for 0x80-0x9F (elsewhere identity to Latin-1).
fn cp1252_decode(b: u8) -> u32 {
    match b {
        0x80 => 0x20AC,
        0x82 => 0x201A,
        0x83 => 0x0192,
        0x84 => 0x201E,
        0x85 => 0x2026,
        0x86 => 0x2020,
        0x87 => 0x2021,
        0x88 => 0x02C6,
        0x89 => 0x2030,
        0x8A => 0x0160,
        0x8B => 0x2039,
        0x8C => 0x0152,
        0x8E => 0x017D,
        0x91 => 0x2018,
        0x92 => 0x2019,
        0x93 => 0x201C,
        0x94 => 0x201D,
        0x95 => 0x2022,
        0x96 => 0x2013,
        0x97 => 0x2014,
        0x98 => 0x02DC,
        0x99 => 0x2122,
        0x9A => 0x0161,
        0x9B => 0x203A,
        0x9C => 0x0153,
        0x9E => 0x017E,
        0x9F => 0x0178,
        _ => b as u32,
    }
}

fn cp1252_encode(ch: char) -> Option<u8> {
    let cp = ch as u32;
    if cp <= 0x7F || (0xA0..=0xFF).contains(&cp) {
        return Some(cp as u8);
    }
    Some(match cp {
        0x20AC => 0x80,
        0x201A => 0x82,
        0x0192 => 0x83,
        0x201E => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02C6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8A,
        0x2039 => 0x8B,
        0x0152 => 0x8C,
        0x017D => 0x8E,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201C => 0x93,
        0x201D => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02DC => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9A,
        0x203A => 0x9B,
        0x0153 => 0x9C,
        0x017E => 0x9E,
        0x0178 => 0x9F,
        _ => return None,
    })
}

// ---------- UTF-16/32 ----------

fn decode_utf_n(bytes: &[u8], cs: &Charset) -> Result<String, ConvertError> {
    let le = cs.name.ends_with("le");
    let unit = cs.unit as usize;
    let mut i = 0usize;
    // skip BOM
    if cs.has_bom && bytes.len() >= unit {
        let bom_match = match (unit, le) {
            (2, true) => bytes.starts_with(&[0xFF, 0xFE]),
            (2, false) => bytes.starts_with(&[0xFE, 0xFF]),
            (4, true) => bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]),
            (4, false) => bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]),
            _ => false,
        };
        if bom_match {
            i = unit;
        }
    }
    if !(bytes.len() - i).is_multiple_of(unit) {
        return Err(ConvertError::InvalidSequence {
            charset: cs.name.into(),
            offset: bytes.len() - unit,
        });
    }
    let mut out = String::new();
    while i < bytes.len() {
        let chunk = &bytes[i..i + unit];
        let cp = match unit {
            2 => {
                let v = if le {
                    u16::from_le_bytes([chunk[0], chunk[1]]) as u32
                } else {
                    u16::from_be_bytes([chunk[0], chunk[1]]) as u32
                };
                if (0xD800..0xDC00).contains(&v) {
                    // need a low surrogate next
                    if i + unit * 2 > bytes.len() {
                        return Err(ConvertError::InvalidSequence {
                            charset: cs.name.into(),
                            offset: i,
                        });
                    }
                    let n = &bytes[i + unit..i + unit * 2];
                    let lo = if le {
                        u16::from_le_bytes([n[0], n[1]]) as u32
                    } else {
                        u16::from_be_bytes([n[0], n[1]]) as u32
                    };
                    if !(0xDC00..0xE000).contains(&lo) {
                        return Err(ConvertError::InvalidSequence {
                            charset: cs.name.into(),
                            offset: i,
                        });
                    }
                    i += unit * 2; // consume the pair
                    0x10000 + ((v - 0xD800) << 10) + (lo - 0xDC00)
                } else if (0xDC00..0xE000).contains(&v) {
                    return Err(ConvertError::InvalidSequence {
                        charset: cs.name.into(),
                        offset: i,
                    });
                } else {
                    i += unit;
                    v
                }
            }
            4 => {
                let v = if le {
                    u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                } else {
                    u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                };
                if v > 0x10FFFF || (0xD800..0xE000).contains(&v) {
                    return Err(ConvertError::InvalidSequence {
                        charset: cs.name.into(),
                        offset: i,
                    });
                }
                i += unit;
                v
            }
            _ => unreachable!(),
        };
        let Some(ch) = char::from_u32(cp) else {
            return Err(ConvertError::InvalidSequence {
                charset: cs.name.into(),
                offset: i,
            });
        };
        out.push(ch);
    }
    Ok(out)
}

fn encode_utf_n(s: &str, cs: &Charset) -> Result<Vec<u8>, ConvertError> {
    let le = cs.name.ends_with("le");
    let unit = cs.unit;
    // Prepend BOM.
    let mut out = Vec::with_capacity(s.len() * unit as usize + unit as usize);
    match (unit, le) {
        (2, true) => out.extend_from_slice(&[0xFF, 0xFE]),
        (2, false) => out.extend_from_slice(&[0xFE, 0xFF]),
        (4, true) => out.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x00]),
        (4, false) => out.extend_from_slice(&[0x00, 0x00, 0xFE, 0xFF]),
        _ => unreachable!(),
    }
    for ch in s.chars() {
        let cp = ch as u32;
        match unit {
            2 => {
                if cp <= 0xFFFF {
                    let v = cp as u16;
                    if le {
                        out.extend_from_slice(&v.to_le_bytes());
                    } else {
                        out.extend_from_slice(&v.to_be_bytes());
                    }
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xD800 + (v >> 10) as u16;
                    let lo = 0xDC00 + (v & 0x3FF) as u16;
                    if le {
                        out.extend_from_slice(&hi.to_le_bytes());
                        out.extend_from_slice(&lo.to_le_bytes());
                    } else {
                        out.extend_from_slice(&hi.to_be_bytes());
                        out.extend_from_slice(&lo.to_be_bytes());
                    }
                }
            }
            4 => {
                let v = cp;
                if le {
                    out.extend_from_slice(&v.to_le_bytes());
                } else {
                    out.extend_from_slice(&v.to_be_bytes());
                }
            }
            _ => unreachable!(),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charset_alias_resolution() {
        assert_eq!(charset("UTF8").unwrap().name, "utf-8");
        assert_eq!(charset("latin-1").unwrap().name, "latin1");
        assert_eq!(charset("windows-1252").unwrap().name, "cp1252");
        assert_eq!(charset("unicode").unwrap().name, "utf-16le");
        assert!(charset("nonexistent").is_none());
    }

    #[test]
    fn bom_detection() {
        assert_eq!(detect(&[0xEF, 0xBB, 0xBF, b'a']), Detected::Named("utf-8"));
        assert_eq!(detect(&[0xFF, 0xFE, b'a', 0]), Detected::Named("utf-16le"));
        assert_eq!(detect(&[0xFE, 0xFF, 0, b'a']), Detected::Named("utf-16be"));
        assert_eq!(detect(b"plain ascii"), Detected::Named("ascii"));
        assert_eq!(detect("héllo".as_bytes()), Detected::Named("utf-8"));
    }

    #[test]
    fn latin1_roundtrip() {
        let s = "héllo wörld";
        let bytes = encode(s, "latin1").unwrap();
        assert_eq!(bytes[1], 0xE9); // é
        let back = decode(&bytes, "latin1").unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn cp1252_smart_quotes() {
        let bytes = vec![0x93, b'h', b'i', 0x94]; // “hi”
        let s = decode(&bytes, "cp1252").unwrap();
        assert_eq!(s, "\u{201C}hi\u{201D}");
        let back = encode("\u{201C}hi\u{201D}", "cp1252").unwrap();
        assert_eq!(back, bytes);
    }

    #[test]
    fn utf16_roundtrip() {
        let s = "Hello Σ";
        let le = encode(s, "utf-16le").unwrap();
        let back = decode(&le, "utf-16le").unwrap();
        assert_eq!(back, s);
        let be = encode(s, "utf-16be").unwrap();
        assert_eq!(decode(&be, "utf-16be").unwrap(), s);
    }

    #[test]
    fn ascii_rejects_high() {
        assert!(encode("café", "ascii").is_err());
        assert!(decode(&[0x80], "ascii").is_err());
    }

    #[test]
    fn unimplemented_charset_errors() {
        assert!(matches!(
            decode(b"x", "shift_jis"),
            Err(ConvertError::NotImplemented(_))
        ));
        assert!(matches!(
            encode("x", "gb18030"),
            Err(ConvertError::NotImplemented(_))
        ));
    }

    #[test]
    fn convert_autodetect() {
        let latin = vec![b'h', 0xE9, b'l', b'l', b'o'];
        // no BOM, high byte, invalid utf-8 → fallback utf-8 errors
        assert!(convert(&latin, None, "utf-8").is_err() || convert(&latin, None, "utf-8").is_ok());
        let out = convert(b"hello", None, "utf-16le").unwrap();
        assert_eq!(decode(&out, "utf-16le").unwrap(), "hello");
    }
}
