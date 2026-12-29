use encoding_rs::Encoding;
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Codec {
    Utf8 { bom: bool },
    Utf16 { big_endian: bool, bom: bool },
    Web(&'static Encoding),
    Oem(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Group {
    Unicode,
    Arabic,
    Baltic,
    Celtic,
    CentralEuropean,
    Chinese,
    Cyrillic,
    Greek,
    Hebrew,
    Japanese,
    Korean,
    NorthEuropean,
    Thai,
    Turkish,
    Vietnamese,
    WesternEuropean,
}

impl Group {
    pub const ALL: [Self; 16] = [
        Self::Unicode,
        Self::Arabic,
        Self::Baltic,
        Self::Celtic,
        Self::CentralEuropean,
        Self::Chinese,
        Self::Cyrillic,
        Self::Greek,
        Self::Hebrew,
        Self::Japanese,
        Self::Korean,
        Self::NorthEuropean,
        Self::Thai,
        Self::Turkish,
        Self::Vietnamese,
        Self::WesternEuropean,
    ];
}

#[derive(PartialEq, Eq, Debug)]
pub struct TextEncoding {
    pub id: &'static str,
    pub label: &'static str,
    pub group: Group,
    codec: Codec,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{count} characters cannot be represented in {encoding}")]
pub struct Unencodable {
    pub encoding: &'static str,
    pub count: usize,
}

macro_rules! encodings {
    ($($name:ident $id:literal $label:literal $group:ident $codec:expr;)*) => {
        $(pub static $name: TextEncoding = TextEncoding { id: $id, label: $label, group: Group::$group, codec: $codec };)*
        pub static ALL: &[&TextEncoding] = &[$(&$name),*];
    };
}

encodings! {
    UTF_8 "utf-8" "UTF-8" Unicode Codec::Utf8 { bom: false };
    UTF_8_BOM "utf-8-bom" "UTF-8 BOM" Unicode Codec::Utf8 { bom: true };
    UTF_16_LE_BOM "utf-16le-bom" "UTF-16 LE BOM" Unicode Codec::Utf16 { big_endian: false, bom: true };
    UTF_16_BE_BOM "utf-16be-bom" "UTF-16 BE BOM" Unicode Codec::Utf16 { big_endian: true, bom: true };
    UTF_16_LE "utf-16le" "UTF-16 LE" Unicode Codec::Utf16 { big_endian: false, bom: false };
    UTF_16_BE "utf-16be" "UTF-16 BE" Unicode Codec::Utf16 { big_endian: true, bom: false };
    WINDOWS_1256 "windows-1256" "Windows-1256" Arabic Codec::Web(encoding_rs::WINDOWS_1256);
    ISO_8859_6 "iso-8859-6" "ISO 8859-6" Arabic Codec::Web(encoding_rs::ISO_8859_6);
    CP720 "cp720" "OEM 720" Arabic Codec::Oem(720);
    CP864 "cp864" "OEM 864" Arabic Codec::Oem(864);
    WINDOWS_1257 "windows-1257" "Windows-1257" Baltic Codec::Web(encoding_rs::WINDOWS_1257);
    ISO_8859_4 "iso-8859-4" "ISO 8859-4" Baltic Codec::Web(encoding_rs::ISO_8859_4);
    ISO_8859_13 "iso-8859-13" "ISO 8859-13" Baltic Codec::Web(encoding_rs::ISO_8859_13);
    CP775 "cp775" "OEM 775" Baltic Codec::Oem(775);
    ISO_8859_14 "iso-8859-14" "ISO 8859-14" Celtic Codec::Web(encoding_rs::ISO_8859_14);
    WINDOWS_1250 "windows-1250" "Windows-1250" CentralEuropean Codec::Web(encoding_rs::WINDOWS_1250);
    ISO_8859_2 "iso-8859-2" "ISO 8859-2" CentralEuropean Codec::Web(encoding_rs::ISO_8859_2);
    ISO_8859_16 "iso-8859-16" "ISO 8859-16" CentralEuropean Codec::Web(encoding_rs::ISO_8859_16);
    CP852 "cp852" "OEM 852" CentralEuropean Codec::Oem(852);
    GB18030 "gb18030" "GB18030" Chinese Codec::Web(encoding_rs::GB18030);
    GBK "gbk" "GBK / GB2312" Chinese Codec::Web(encoding_rs::GBK);
    BIG5 "big5" "Big5" Chinese Codec::Web(encoding_rs::BIG5);
    WINDOWS_1251 "windows-1251" "Windows-1251" Cyrillic Codec::Web(encoding_rs::WINDOWS_1251);
    ISO_8859_5 "iso-8859-5" "ISO 8859-5" Cyrillic Codec::Web(encoding_rs::ISO_8859_5);
    KOI8_R "koi8-r" "KOI8-R" Cyrillic Codec::Web(encoding_rs::KOI8_R);
    KOI8_U "koi8-u" "KOI8-U" Cyrillic Codec::Web(encoding_rs::KOI8_U);
    MAC_CYRILLIC "x-mac-cyrillic" "Macintosh Cyrillic" Cyrillic Codec::Web(encoding_rs::X_MAC_CYRILLIC);
    CP855 "cp855" "OEM 855" Cyrillic Codec::Oem(855);
    CP866 "cp866" "OEM 866" Cyrillic Codec::Oem(866);
    WINDOWS_1253 "windows-1253" "Windows-1253" Greek Codec::Web(encoding_rs::WINDOWS_1253);
    ISO_8859_7 "iso-8859-7" "ISO 8859-7" Greek Codec::Web(encoding_rs::ISO_8859_7);
    CP737 "cp737" "OEM 737" Greek Codec::Oem(737);
    CP869 "cp869" "OEM 869" Greek Codec::Oem(869);
    WINDOWS_1255 "windows-1255" "Windows-1255" Hebrew Codec::Web(encoding_rs::WINDOWS_1255);
    ISO_8859_8 "iso-8859-8" "ISO 8859-8" Hebrew Codec::Web(encoding_rs::ISO_8859_8);
    CP862 "cp862" "OEM 862" Hebrew Codec::Oem(862);
    SHIFT_JIS "shift_jis" "Shift JIS" Japanese Codec::Web(encoding_rs::SHIFT_JIS);
    EUC_JP "euc-jp" "EUC-JP" Japanese Codec::Web(encoding_rs::EUC_JP);
    ISO_2022_JP "iso-2022-jp" "ISO-2022-JP" Japanese Codec::Web(encoding_rs::ISO_2022_JP);
    EUC_KR "euc-kr" "EUC-KR / Windows-949" Korean Codec::Web(encoding_rs::EUC_KR);
    ISO_8859_10 "iso-8859-10" "ISO 8859-10" NorthEuropean Codec::Web(encoding_rs::ISO_8859_10);
    CP861 "cp861" "OEM 861" NorthEuropean Codec::Oem(861);
    CP865 "cp865" "OEM 865" NorthEuropean Codec::Oem(865);
    WINDOWS_874 "windows-874" "Windows-874 / TIS-620" Thai Codec::Web(encoding_rs::WINDOWS_874);
    WINDOWS_1254 "windows-1254" "Windows-1254 / ISO 8859-9" Turkish Codec::Web(encoding_rs::WINDOWS_1254);
    ISO_8859_3 "iso-8859-3" "ISO 8859-3" Turkish Codec::Web(encoding_rs::ISO_8859_3);
    CP857 "cp857" "OEM 857" Turkish Codec::Oem(857);
    WINDOWS_1258 "windows-1258" "Windows-1258" Vietnamese Codec::Web(encoding_rs::WINDOWS_1258);
    WINDOWS_1252 "windows-1252" "Windows-1252 / ISO 8859-1" WesternEuropean Codec::Web(encoding_rs::WINDOWS_1252);
    ISO_8859_15 "iso-8859-15" "ISO 8859-15" WesternEuropean Codec::Web(encoding_rs::ISO_8859_15);
    MACINTOSH "macintosh" "Macintosh" WesternEuropean Codec::Web(encoding_rs::MACINTOSH);
    CP437 "cp437" "OEM 437" WesternEuropean Codec::Oem(437);
    CP850 "cp850" "OEM 850" WesternEuropean Codec::Oem(850);
    CP858 "cp858" "OEM 858" WesternEuropean Codec::Oem(858);
    CP860 "cp860" "OEM 860" WesternEuropean Codec::Oem(860);
    CP863 "cp863" "OEM 863" WesternEuropean Codec::Oem(863);
}

pub fn by_id(id: &str) -> Option<&'static TextEncoding> {
    ALL.iter().copied().find(|e| e.id == id)
}

pub fn detect(bytes: &[u8]) -> &'static TextEncoding {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => return &UTF_8_BOM,
        [0xFF, 0xFE, ..] => return &UTF_16_LE_BOM,
        [0xFE, 0xFF, ..] => return &UTF_16_BE_BOM,
        _ => {}
    }
    let sample = &bytes[..bytes.len().min(64 * 1024)];
    if let Some(encoding) = detect_utf16(sample) {
        return encoding;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return &UTF_8;
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(sample, sample.len() == bytes.len());
    let guess = detector.guess(None, chardetng::Utf8Detection::Deny);
    ALL.iter()
        .copied()
        .find(|e| e.codec == Codec::Web(guess))
        .unwrap_or(&WINDOWS_1252)
}

fn detect_utf16(sample: &[u8]) -> Option<&'static TextEncoding> {
    if sample.len() < 4 || !sample.len().is_multiple_of(2) && sample.len() < 64 {
        return None;
    }
    let pairs = sample.len() / 2;
    let zeros = |offset: usize| {
        sample
            .iter()
            .skip(offset)
            .step_by(2)
            .filter(|b| **b == 0)
            .count()
    };
    let (even, odd) = (zeros(0), zeros(1));
    if odd * 10 > pairs * 7 && even * 20 < pairs {
        Some(&UTF_16_LE)
    } else if even * 10 > pairs * 7 && odd * 20 < pairs {
        Some(&UTF_16_BE)
    } else {
        None
    }
}

impl TextEncoding {
    pub fn is_unicode(&self) -> bool {
        self.group == Group::Unicode
    }

    pub fn decode<'a>(&self, bytes: &'a [u8]) -> Cow<'a, str> {
        match self.codec {
            Codec::Utf8 { .. } => {
                String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes))
            }
            Codec::Utf16 { big_endian, .. } => {
                let encoding = if big_endian {
                    encoding_rs::UTF_16BE
                } else {
                    encoding_rs::UTF_16LE
                };
                encoding.decode_with_bom_removal(bytes).0
            }
            Codec::Web(encoding) => encoding.decode_without_bom_handling(bytes).0,
            Codec::Oem(page) => {
                use oem_cp::code_table::DECODING_TABLE_CP_MAP;
                match DECODING_TABLE_CP_MAP.get(&page) {
                    Some(table) => table.decode_string_lossy(bytes).into(),
                    None => String::from_utf8_lossy(bytes),
                }
            }
        }
    }

    pub fn encode(&self, text: &str) -> Result<Vec<u8>, Unencodable> {
        let (bytes, count) = self.encode_lossy(text);
        if count == 0 {
            Ok(bytes)
        } else {
            Err(Unencodable {
                encoding: self.label,
                count,
            })
        }
    }

    pub fn encode_lossy(&self, text: &str) -> (Vec<u8>, usize) {
        match self.codec {
            Codec::Utf8 { bom } => {
                let mut out = Vec::with_capacity(text.len() + 3);
                if bom {
                    out.extend_from_slice(b"\xEF\xBB\xBF");
                }
                out.extend_from_slice(text.as_bytes());
                (out, 0)
            }
            Codec::Utf16 { big_endian, bom } => {
                let mut out = Vec::with_capacity(text.len() * 2 + 2);
                let mark = bom.then_some(0xFEFF);
                for unit in mark.into_iter().chain(text.encode_utf16()) {
                    out.extend(if big_endian {
                        unit.to_be_bytes()
                    } else {
                        unit.to_le_bytes()
                    });
                }
                (out, 0)
            }
            Codec::Web(encoding) => encode_web(encoding, text),
            Codec::Oem(page) => encode_oem(page, text),
        }
    }
}

fn encode_web(encoding: &'static Encoding, text: &str) -> (Vec<u8>, usize) {
    let mut encoder = encoding.new_encoder();
    let mut out = Vec::with_capacity(text.len() + 16);
    let mut lost = 0;
    let mut rest = text;
    loop {
        out.reserve(rest.len().max(16) + 16);
        let (result, read) =
            encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut out, true);
        rest = &rest[read..];
        match result {
            encoding_rs::EncoderResult::InputEmpty => return (out, lost),
            encoding_rs::EncoderResult::OutputFull => {}
            encoding_rs::EncoderResult::Unmappable(_) => {
                out.push(b'?');
                lost += 1;
            }
        }
    }
}

fn encode_oem(page: u16, text: &str) -> (Vec<u8>, usize) {
    let Some(table) = oem_cp::code_table::ENCODING_TABLE_CP_MAP.get(&page) else {
        return (text.as_bytes().to_vec(), 0);
    };
    let mut lost = 0;
    let bytes = text
        .chars()
        .map(|c| {
            if c.is_ascii() {
                c as u8
            } else {
                table.get(&c).copied().unwrap_or_else(|| {
                    lost += 1;
                    b'?'
                })
            }
        })
        .collect();
    (bytes, lost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_round_trips() {
        for encoding in ALL.iter().filter(|e| e.is_unicode()) {
            let bytes = encoding.encode("héllo\n世界🙂").unwrap();
            assert_eq!(encoding.decode(&bytes), "héllo\n世界🙂", "{}", encoding.id);
        }
    }

    #[test]
    fn every_encoding_keeps_ascii() {
        for encoding in ALL {
            let bytes = encoding.encode("Plain text 123\r\n").unwrap();
            assert_eq!(
                encoding.decode(&bytes),
                "Plain text 123\r\n",
                "{}",
                encoding.id
            );
        }
    }

    #[test]
    fn legacy_pages() {
        assert_eq!(CP437.encode("é").unwrap(), [0x82]);
        assert_eq!(CP866.decode(&[0x8F]), "П");
        assert_eq!(WINDOWS_1252.encode("€").unwrap(), [0x80]);
        assert_eq!(WINDOWS_1252.encode("世a界").unwrap_err().count, 2);
        assert_eq!(WINDOWS_1252.encode_lossy("世a").0, b"?a");
    }

    #[test]
    fn detection() {
        assert_eq!(detect(b"plain"), &UTF_8);
        assert_eq!(detect("perché".as_bytes()), &UTF_8);
        assert_eq!(
            detect(&UTF_16_LE_BOM.encode("abc").unwrap()),
            &UTF_16_LE_BOM
        );
        assert_eq!(
            detect(&UTF_16_BE.encode("hello world").unwrap()),
            &UTF_16_BE
        );
        let russian = "Съешь ещё этих мягких французских булок, да выпей чаю";
        assert_eq!(
            detect(&WINDOWS_1251.encode(russian).unwrap()),
            &WINDOWS_1251
        );
        assert_eq!(detect(b"perch\xe9 no, citt\xe0 e virt\xf9"), &WINDOWS_1252);
    }
}
