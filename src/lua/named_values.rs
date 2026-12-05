pub fn name_of<T: PartialEq + Copy>(table: &[(&'static str, T)], value: T) -> Option<&'static str> {
    table.iter().find(|(_, candidate)| *candidate == value).map(|(name, _)| *name)
}

pub fn value_named<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table.iter().find(|(candidate, _)| *candidate == name).map(|(_, value)| *value)
}

pub fn names<T>(table: &[(&'static str, T)]) -> impl Iterator<Item = &'static str> {
    table.iter().map(|(name, _)| *name)
}

pub fn quoted_name_list<T>(table: &[(&'static str, T)]) -> String {
    let quoted: Vec<String> = names(table).map(|name| format!("{name:?}")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_list_ends_with_or() {
        assert_eq!(quoted_name_list(&[("left", 0), ("center", 1), ("right", 2)]), "\"left\", \"center\" or \"right\"");
    }
}
