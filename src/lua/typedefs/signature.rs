#[derive(Debug)]
pub struct Param<'a> {
    pub name: &'a str,
    pub lua_type: &'a str,
}

#[derive(Debug)]
pub struct FunctionSignature<'a> {
    pub name: &'a str,
    pub generics: Option<&'a str>,
    pub params: Vec<Param<'a>>,
    pub returns: Option<&'a str>,
    pub description: Option<&'a str>,
}

#[derive(Debug)]
pub struct FieldSignature<'a> {
    pub name: &'a str,
    pub lua_type: &'a str,
    pub description: Option<&'a str>,
}

pub fn signature_name(signature: &str) -> &str {
    let end = signature.find(['(', ':', '<']).unwrap_or(signature.len());
    signature[..end].trim()
}

fn split_description(text: &str) -> (&str, Option<&str>) {
    match text.split_once(" # ") {
        Some((signature, description)) => (signature.trim(), Some(description.trim())),
        None => (text.trim(), None),
    }
}

fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = vec![];
    let mut depth = 0i32;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' | '>' => depth -= 1,
            _ if character == separator && depth == 0 => {
                parts.push(text[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts
}

fn closing_paren(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (index, character) in text[open..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + index);
                }
            }
            _ => {}
        }
    }
    None
}

impl<'a> FunctionSignature<'a> {
    pub fn parse(text: &'a str) -> Result<Self, String> {
        let (signature, description) = split_description(text);
        let open = signature.find('(').ok_or_else(|| format!("{text:?} has no parameter list"))?;
        let close = closing_paren(signature, open).ok_or_else(|| format!("{text:?} has an unclosed parameter list"))?;
        let (name, generics) = match signature[..open].trim().split_once('<') {
            Some((name, generics)) => (name, Some(generics.strip_suffix('>').ok_or_else(|| format!("{text:?} has unclosed generics"))?)),
            None => (signature[..open].trim(), None),
        };
        let params_text = signature[open + 1..close].trim();
        let params = if params_text.is_empty() {
            vec![]
        } else {
            split_top_level(params_text, ',')
                .into_iter()
                .map(|param| {
                    let (name, lua_type) = param.split_once(':').ok_or_else(|| format!("parameter {param:?} of {text:?} has no type"))?;
                    Ok(Param { name: name.trim(), lua_type: lua_type.trim() })
                })
                .collect::<Result<_, String>>()?
        };
        let rest = signature[close + 1..].trim();
        let returns = match rest.strip_prefix(':') {
            Some(returns) => Some(returns.trim()),
            None if rest.is_empty() => None,
            None => return Err(format!("{text:?} has {rest:?} after its parameters")),
        };
        Ok(Self { name, generics, params, returns, description })
    }

    pub fn lua_fun_type(&self, self_type: Option<&str>) -> String {
        let params = self_type
            .map(|self_type| format!("self: {self_type}"))
            .into_iter()
            .chain(self.params.iter().map(|param| format!("{}: {}", param.name, param.lua_type)))
            .collect::<Vec<_>>()
            .join(", ");
        match self.returns {
            Some(returns) => format!("fun({params}): {returns}"),
            None => format!("fun({params})"),
        }
    }

    pub fn param_names(&self) -> String {
        self.params.iter().map(|param| param.name).collect::<Vec<_>>().join(", ")
    }
}

impl<'a> FieldSignature<'a> {
    pub fn parse(text: &'a str) -> Result<Self, String> {
        let (signature, description) = split_description(text);
        let (name, lua_type) = signature.split_once(':').ok_or_else(|| format!("field {text:?} has no type"))?;
        Ok(Self { name: name.trim(), lua_type: lua_type.trim(), description })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_keeps_nested_types_whole() {
        let signature =
            FunctionSignature::parse("measure(text: string, options: { wrap: boolean? }?, done: fun(a: integer, b: string)): Rect, Rect # lays text out")
                .unwrap();
        assert_eq!(signature.name, "measure");
        let params: Vec<_> = signature.params.iter().map(|param| (param.name, param.lua_type)).collect();
        assert_eq!(params, [("text", "string"), ("options", "{ wrap: boolean? }?"), ("done", "fun(a: integer, b: string)")]);
        assert_eq!(signature.returns, Some("Rect, Rect"));
        assert_eq!(signature.description, Some("lays text out"));
    }

    #[test]
    fn a_signature_may_name_its_own_generics() {
        let signature = FunctionSignature::parse("map<U>(fn: fun(item: T): U): List<U>").unwrap();
        assert_eq!((signature.name, signature.generics, signature.returns), ("map", Some("U"), Some("List<U>")));
        assert_eq!(signature_name("map<U>(fn: fun(item: T): U): List<U>"), "map");
    }

    #[test]
    fn a_signature_without_a_return_returns_nothing() {
        let signature = FunctionSignature::parse("close()").unwrap();
        assert_eq!((signature.name, signature.params.len(), signature.returns), ("close", 0, None));
        assert_eq!(signature.lua_fun_type(Some("Window")), "fun(self: Window)");
    }

    #[test]
    fn a_field_has_a_name_a_type_and_maybe_a_description() {
        let field = FieldSignature::parse("box: WindowBox # the drawn geometry").unwrap();
        assert_eq!((field.name, field.lua_type, field.description), ("box", "WindowBox", Some("the drawn geometry")));
        assert_eq!(signature_name("size: Size?"), "size");
        assert_eq!(signature_name("focus(target: FocusTarget?)"), "focus");
    }

    #[test]
    fn a_malformed_signature_says_what_is_wrong() {
        assert!(FunctionSignature::parse("close").unwrap_err().contains("no parameter list"));
        assert!(FunctionSignature::parse("focus(target)").unwrap_err().contains("has no type"));
        assert!(FunctionSignature::parse("focus() nil").unwrap_err().contains("after its parameters"));
    }
}
