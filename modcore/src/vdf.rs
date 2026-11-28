//! Minimal parser for Valve's KeyValues text format (libraryfolders.vdf, appmanifest_*.acf).

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Case-insensitive child lookup.
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Vdf::Str(s)) => Some(s),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(items) => items,
            _ => &[],
        }
    }
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

#[derive(Debug, PartialEq)]
enum Tok {
    S(String),
    Open,
    Close,
}

impl<'a> Lexer<'a> {
    fn next_tok(&mut self) -> Option<Tok> {
        loop {
            let c = *self.chars.peek()?;
            if c.is_whitespace() {
                self.chars.next();
                continue;
            }
            if c == '/' {
                // `// comment`
                self.chars.next();
                if self.chars.peek() == Some(&'/') {
                    while let Some(c) = self.chars.next() {
                        if c == '\n' {
                            break;
                        }
                    }
                    continue;
                }
                return Some(Tok::S(self.bare(String::from("/"))));
            }
            if c == '{' {
                self.chars.next();
                return Some(Tok::Open);
            }
            if c == '}' {
                self.chars.next();
                return Some(Tok::Close);
            }
            if c == '[' {
                // conditional like [$WIN32]: skip
                while let Some(c) = self.chars.next() {
                    if c == ']' {
                        break;
                    }
                }
                continue;
            }
            if c == '"' {
                self.chars.next();
                let mut s = String::new();
                while let Some(c) = self.chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match self.chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => break,
                        },
                        o => s.push(o),
                    }
                }
                return Some(Tok::S(s));
            }
            return Some(Tok::S(self.bare(String::new())));
        }
    }
    fn bare(&mut self, mut s: String) -> String {
        while let Some(&c) = self.chars.peek() {
            if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                break;
            }
            s.push(c);
            self.chars.next();
        }
        s
    }
}

fn parse_obj(lx: &mut Lexer, top: bool) -> Vdf {
    let mut items = Vec::new();
    loop {
        let key = match lx.next_tok() {
            Some(Tok::S(k)) => k,
            Some(Tok::Close) if !top => break,
            Some(_) => continue,
            None => break,
        };
        match lx.next_tok() {
            Some(Tok::S(v)) => items.push((key, Vdf::Str(v))),
            Some(Tok::Open) => items.push((key, parse_obj(lx, false))),
            Some(Tok::Close) => {
                items.push((key, Vdf::Str(String::new())));
                if !top {
                    break;
                }
            }
            None => {
                items.push((key, Vdf::Str(String::new())));
                break;
            }
        }
    }
    Vdf::Obj(items)
}

/// Parses a whole document; the result is an object holding the top-level keys.
pub fn parse(text: &str) -> Vdf {
    let text = text.trim_start_matches('\u{feff}');
    let mut lx = Lexer { chars: text.chars().peekable() };
    parse_obj(&mut lx, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_libraryfolders() {
        let t = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps"
		{
			"228980"		"292843869"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;
        let v = parse(t);
        let lf = v.get("LibraryFolders").unwrap();
        assert_eq!(lf.entries().len(), 2);
        assert_eq!(lf.get("0").unwrap().str("path"), Some(r"C:\Program Files (x86)\Steam"));
        assert_eq!(lf.get("1").unwrap().str("PATH"), Some(r"D:\SteamLibrary"));
    }

    #[test]
    fn parses_acf() {
        let t = "\"AppState\"\n{\n\t\"appid\"\t\t\"3241660\"\n\t\"installdir\"\t\t\"REPO\"\n\t\"buildid\"\t\t\"20481234\"\n\t\"LastUpdated\"\t\t\"1764200000\"\n}\n";
        let v = parse(t);
        let a = v.get("appstate").unwrap();
        assert_eq!(a.str("installdir"), Some("REPO"));
        assert_eq!(a.str("buildid"), Some("20481234"));
    }
}
