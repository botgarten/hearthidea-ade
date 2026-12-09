//! Ranking for Search Everywhere: exact > prefix > word start > substring > initials ("SE" →
//! "SearchEverywhere") > all words somewhere.

fn is_word_start(chars: &[char], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let (c, p) = (chars[i], chars[i - 1]);
    !p.is_alphanumeric() || (c.is_uppercase() && p.is_lowercase()) || (c.is_numeric() && !p.is_numeric())
}

fn initials(text: &[char], query: &[char]) -> bool {
    fn m(t: &[char], q: &[char], ti: usize, qi: usize, in_word: bool, budget: &mut u32) -> bool {
        if qi == q.len() {
            return true;
        }
        if ti >= t.len() || *budget == 0 {
            return false;
        }
        *budget -= 1;
        let same = |i: usize| t[i].to_lowercase().eq(q[qi].to_lowercase());
        if in_word && same(ti) && m(t, q, ti + 1, qi + 1, true, budget) {
            return true;
        }
        (ti..t.len()).any(|j| is_word_start(t, j) && same(j) && m(t, q, j + 1, qi + 1, true, budget))
    }
    let mut budget = 20_000;
    query.len() <= 12 && m(text, query, 0, 0, false, &mut budget)
}

pub fn score(text: &str, query: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let t = text.to_lowercase();
    if t == q {
        return Some(1000);
    }
    let tc: Vec<char> = text.chars().collect();
    if let Some(byte) = t.find(&q) {
        let offset = t[..byte].chars().count() as i32;
        let mut s = 700 - offset.min(200);
        if offset == 0 {
            s += 150;
        } else if tc.len() == t.chars().count() && is_word_start(&tc, offset as usize) {
            s += 80;
        }
        let diff = (t.chars().count() as i32 - q.chars().count() as i32).min(100);
        return Some(s - diff / 4);
    }
    let qc: Vec<char> = q.chars().collect();
    if !q.contains(' ') && initials(&tc, &qc) {
        return Some(400 - (tc.len() as i32).min(100));
    }
    let terms: Vec<&str> = q.split(' ').filter(|s| !s.is_empty()).collect();
    if terms.len() > 1 && terms.iter().all(|w| t.contains(w)) {
        return Some(300 - (t.chars().count() as i32).min(100));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranks() {
        assert_eq!(score("Main.rs", "main.rs"), Some(1000));
        assert!(score("SearchEverywhere.swift", "se").unwrap() > score("UseCase.swift", "se").unwrap());
        assert!(score("SearchEverywhere", "sev").is_some());
        assert!(score("abc", "xyz").is_none());
        assert!(score("git host tests", "host git").is_some());
    }
}
