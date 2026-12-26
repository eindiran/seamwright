//! One text for several sizes: "cut 80 / 84 / 88 mm" where only the numbers differ.

/// A text in turns of words and numbers.
fn parts(text: &str) -> Vec<(bool, &str)> {
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut start = 0;
    let mut was_digits = false;
    let bytes = text.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        let is_digit = byte.is_ascii_digit();
        // A point belongs to a number between two digits.
        let is_point =
            *byte == b'.' && was_digits && bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        let is_number = is_digit || is_point;
        if is_number != was_digits {
            if start < i {
                out.push((was_digits, &text[start..i]));
            }
            start = i;
            was_digits = is_number;
        }
    }
    if start < text.len() {
        out.push((was_digits, &text[start..]));
    }
    out
}

/// A text without its numbers, to find the same finding in another size.
pub(crate) fn words(text: &str) -> String {
    let parts = parts(text).into_iter();
    parts
        .map(|(is_number, text)| if is_number { "#" } else { text })
        .collect()
}

/// The texts as one, when they differ in numbers only. Numbers that differ are listed in the order
/// of the texts.
pub(crate) fn merged(texts: &[&str]) -> Option<String> {
    let all: Vec<_> = texts.iter().map(|t| parts(t)).collect();
    let first = all.first()?;
    let mut out = String::new();
    for (i, (is_number, text)) in first.iter().enumerate() {
        let same: Option<Vec<&str>> = all
            .iter()
            .map(|parts| parts.get(i).filter(|p| p.0 == *is_number).map(|p| p.1))
            .collect();
        let same = same?;
        if same.iter().all(|t| t == text) {
            out += text;
        } else if *is_number {
            out += &same.join(" / ");
        } else {
            return None;
        }
    }
    all.iter()
        .all(|parts| parts.len() == first.len())
        .then_some(out)
}

/// The same list for every size, as one. An entry whose words differ is given for each size, with
/// the size's name before it.
pub(crate) fn merged_lists(lists: &[Vec<String>], names: &[&str]) -> Vec<String> {
    let Some(first) = lists.first() else {
        return Vec::new();
    };
    if lists.len() == 1 {
        return first.clone();
    }
    let each = |texts: Vec<&str>| -> Vec<String> {
        let pairs = names.iter().zip(texts);
        pairs
            .map(|(name, text)| format!("Size {name}: {text}"))
            .collect()
    };
    if lists.iter().any(|l| l.len() != first.len()) {
        // Entries that every size has with the same words come first, and then what is left.
        let mut left: Vec<Vec<&str>> = lists
            .iter()
            .map(|l| l.iter().map(String::as_str).collect())
            .collect();
        let mut out = Vec::new();
        for text in first {
            let key = words(text);
            let places: Option<Vec<usize>> = left
                .iter()
                .map(|l| l.iter().position(|t| words(t) == key))
                .collect();
            let Some(places) = places else { continue };
            let same = left.iter_mut().zip(places).map(|(l, i)| l.remove(i));
            out.extend(merged(&same.collect::<Vec<_>>()));
        }
        for (name, list) in names.iter().zip(left) {
            out.extend(list.iter().map(|text| format!("Size {name}: {text}")));
        }
        return out;
    }
    (0..first.len())
        .flat_map(|i| {
            let texts: Vec<&str> = lists.iter().map(|l| l[i].as_str()).collect();
            merged(&texts).map_or_else(|| each(texts.clone()), |one| vec![one])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_differ_are_listed() {
        let one = merged(&[
            "Sew pocket2 at 9.5 mm, 80 mm long.",
            "Sew pocket2 at 9.5 mm, 104 mm long.",
        ]);
        assert_eq!(one.unwrap(), "Sew pocket2 at 9.5 mm, 80 / 104 mm long.");
        assert_eq!(merged(&["Ease 4 mm in", "Stretch 4 mm"]), None);
        assert_eq!(merged(&["1 zip", "1 zip, 2 snaps"]), None);
    }

    #[test]
    fn entries_with_other_words_are_given_for_each_size() {
        let lists = [
            vec!["Cut 1 at 20 mm".to_owned(), "Ease it".to_owned()],
            vec!["Cut 1 at 24 mm".to_owned(), "Stretch it".to_owned()],
        ];
        let one = merged_lists(&lists, &["S", "M"]);
        assert_eq!(
            one,
            [
                "Cut 1 at 20 / 24 mm",
                "Size S: Ease it",
                "Size M: Stretch it"
            ]
        );

        let lists = [
            vec!["1 zip".to_owned(), "Cord, 90 cm".to_owned()],
            vec!["Cord, 98 cm".to_owned()],
        ];
        let one = merged_lists(&lists, &["S", "M"]);
        assert_eq!(one, ["Cord, 90 / 98 cm", "Size S: 1 zip"]);
    }
}
