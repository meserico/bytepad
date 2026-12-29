const TABLE: &[(&str, &str, i32)] = &[
    ("normal", "Plain text", 46016),
    ("php", "PHP", 46008),
    ("c", "C", 46002),
    ("cpp", "C++", 46003),
    ("cs", "C#", 46023),
    ("objc", "Objective-C", 46014),
    ("java", "Java", 46004),
    ("rc", "Resource script", 46017),
    ("html", "HTML", 46005),
    ("xml", "XML", 46006),
    ("makefile", "Makefile", 46018),
    ("pascal", "Pascal", 46011),
    ("batch", "Batch", 46022),
    ("ini", "INI", 46019),
    ("nfo", "NFO", 46015),
    ("udf", "User-defined", 0),
    ("asp", "ASP", 46009),
    ("sql", "SQL", 46020),
    ("vb", "Visual Basic", 46021),
    ("javascript", "Embedded JavaScript", 0),
    ("css", "CSS", 46010),
    ("perl", "Perl", 46013),
    ("python", "Python", 46012),
    ("lua", "Lua", 46024),
    ("tex", "TeX", 46025),
    ("fortran", "Fortran (free form)", 46026),
    ("bash", "Shell", 46027),
    ("actionscript", "ActionScript", 46028),
    ("nsis", "NSIS", 46029),
    ("tcl", "Tcl", 46030),
    ("lisp", "Lisp", 46031),
    ("scheme", "Scheme", 46032),
    ("asm", "Assembly", 46033),
    ("diff", "Diff", 46034),
    ("props", "Properties", 46035),
    ("postscript", "PostScript", 46036),
    ("ruby", "Ruby", 46037),
    ("smalltalk", "Smalltalk", 46038),
    ("vhdl", "VHDL", 46039),
    ("kix", "KiXtart", 46041),
    ("autoit", "AutoIt", 46044),
    ("caml", "CAML", 46040),
    ("ada", "Ada", 46042),
    ("verilog", "Verilog", 46043),
    ("matlab", "MATLAB", 46045),
    ("haskell", "Haskell", 46046),
    ("inno", "Inno Setup", 46047),
    ("searchResult", "Search results", 0),
    ("cmake", "CMake", 46048),
    ("yaml", "YAML", 46049),
    ("cobol", "COBOL", 46050),
    ("gui4cli", "Gui4Cli", 46052),
    ("d", "D", 46051),
    ("powershell", "PowerShell", 46053),
    ("r", "R", 46054),
    ("jsp", "JSP", 46055),
    ("coffeescript", "CoffeeScript", 46056),
    ("json", "JSON", 46057),
    ("javascript.js", "JavaScript", 46007),
    ("fortran77", "Fortran (fixed form)", 46058),
    ("baanc", "BaanC", 46059),
    ("srec", "S-Record", 46060),
    ("ihex", "Intel HEX", 46061),
    ("tehex", "Tektronix HEX", 46062),
    ("swift", "Swift", 46063),
    ("asn1", "ASN.1", 46064),
    ("avs", "AviSynth", 46065),
    ("blitzbasic", "BlitzBasic", 46066),
    ("purebasic", "PureBasic", 46067),
    ("freebasic", "FreeBasic", 46068),
    ("csound", "Csound", 46069),
    ("erlang", "Erlang", 46070),
    ("escript", "ESCRIPT", 46071),
    ("forth", "Forth", 46072),
    ("latex", "LaTeX", 46073),
    ("mmixal", "MMIXAL", 46074),
    ("nim", "Nim", 46075),
    ("nncrontab", "Nncrontab", 46076),
    ("oscript", "OScript", 46077),
    ("rebol", "REBOL", 46078),
    ("registry", "Registry", 46079),
    ("rust", "Rust", 46080),
    ("spice", "SPICE", 46081),
    ("txt2tags", "txt2tags", 46082),
    ("visualprolog", "Visual Prolog", 46083),
    ("typescript", "TypeScript", 46084),
    ("json5", "JSON5", 46085),
    ("mssql", "Transact-SQL", 46086),
    ("gdscript", "GDScript", 46087),
    ("hollywood", "Hollywood", 46088),
    ("go", "Go", 46089),
    ("raku", "Raku", 46090),
    ("toml", "TOML", 46091),
    ("sas", "SAS", 46092),
    ("errorlist", "Error list", 46093),
    ("escseq", "ANSI escapes", 46094),
    ("fcST", "Structured Text", 46095),
    ("ext", "External", 0),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Language(u8);

impl Language {
    pub const PLAIN: Language = Language(0);
    pub const USER_DEFINED: Language = Language(15);

    pub fn all() -> impl Iterator<Item = Language> {
        (0..TABLE.len() as u8).map(Language)
    }

    pub fn from_code(code: i64) -> Option<Self> {
        u8::try_from(code)
            .ok()
            .filter(|&index| usize::from(index) < TABLE.len())
            .map(Language)
    }

    pub fn code(self) -> i64 {
        self.0.into()
    }

    pub fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("javascript") {
            return Self::from_name("javascript.js");
        }
        Self::all().find(|language| {
            language.name().eq_ignore_ascii_case(name)
                || language.description().eq_ignore_ascii_case(name)
        })
    }

    pub fn from_menu_command(id: i32) -> Option<Self> {
        Self::all().find(|language| id != 0 && TABLE[usize::from(language.0)].2 == id)
    }

    pub fn name(self) -> &'static str {
        TABLE[usize::from(self.0)].0
    }

    pub fn description(self) -> &'static str {
        TABLE[usize::from(self.0)].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_names_agree() {
        assert_eq!(Language::from_name("C++"), Language::from_code(3));
        assert_eq!(Language::from_name("rust"), Language::from_code(81));
        assert_eq!(Language::from_name("JavaScript"), Language::from_code(58));
        assert_eq!(Language::from_name("ext"), Language::from_code(97));
        assert_eq!(Language::from_menu_command(46016), Some(Language::PLAIN));
        assert_eq!(Language::from_code(-1), None);
        assert_eq!(Language::from_code(10_000), None);
    }
}
