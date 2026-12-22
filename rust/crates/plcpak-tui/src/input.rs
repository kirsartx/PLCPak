fn push_trimmed(out: &mut Vec<String>, text: &str) {
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
}

pub fn parse_dropped(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !text.contains('"') {
        for line in text.lines() {
            push_trimmed(&mut out, line);
        }
        return out;
    }
    let mut in_quotes = false;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '"' => {
                if in_quotes {
                    push_trimmed(&mut out, &current);
                    current.clear();
                }
                in_quotes = !in_quotes;
            }
            c if in_quotes => current.push(c),
            c if c.is_whitespace() => {
                push_trimmed(&mut out, &current);
                current.clear();
            }
            c => current.push(c),
        }
    }
    push_trimmed(&mut out, &current);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_paths_keep_spaces() {
        assert_eq!(
            parse_dropped("\"D:\\a b\" \"D:\\c\""),
            vec!["D:\\a b".to_string(), "D:\\c".to_string()]
        );
    }

    #[test]
    fn unquoted_lines_are_separate_paths() {
        assert_eq!(
            parse_dropped("D:\\x\r\nD:\\y\n"),
            vec!["D:\\x".to_string(), "D:\\y".to_string()]
        );
    }

    #[test]
    fn single_unquoted_path_with_spaces_stays_whole() {
        assert_eq!(
            parse_dropped("  D:\\my game  "),
            vec!["D:\\my game".to_string()]
        );
    }
}
