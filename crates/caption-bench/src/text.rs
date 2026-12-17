//! Frozen V1 text normalisation (benchmark-v1.md 4.1).

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑' | '‒' | '–' | '—' | '―' | '−')
}

/// Lower-case, unify apostrophes, dashes to spaces, drop punctuation, collapse spaces.
pub fn normalize(s: &str) -> String {
    let lowered: Vec<char> = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '’' | '‘' | '´' | '`' => '\'',
            c if is_dash(c) => ' ',
            c => c,
        })
        .collect();
    let mut out = String::with_capacity(lowered.len());
    for (i, &c) in lowered.iter().enumerate() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if c.is_whitespace() {
            out.push(' ');
        } else if c == '\'' {
            let prev = i
                .checked_sub(1)
                .and_then(|j| lowered.get(j))
                .is_some_and(|p| p.is_alphabetic());
            let next = lowered.get(i + 1).is_some_and(|n| n.is_alphabetic());
            if prev && next {
                out.push(c);
            } else {
                out.push(' ');
            }
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn words(norm: &str) -> Vec<String> {
    norm.split_whitespace().map(str::to_owned).collect()
}

/// Characters of the normalised text without whitespace (CER tokens).
pub fn chars(norm: &str) -> Vec<String> {
    norm.chars()
        .filter(|c| !c.is_whitespace())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_basic() {
        assert_eq!(normalize("Hello, World! It's   co-op."), "hello world it's co op");
    }

    #[test]
    fn norm_keeps_accents_and_hangul() {
        assert_eq!(normalize("¿Qué tal? Ça va."), "qué tal ça va");
        assert_eq!(normalize("안녕하세요, 여러분!"), "안녕하세요 여러분");
    }

    #[test]
    fn norm_quotes() {
        assert_eq!(normalize("don’t"), "don't");
        assert_eq!(normalize("'quoted'"), "quoted");
    }
}
