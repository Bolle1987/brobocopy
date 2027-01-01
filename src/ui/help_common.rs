// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

pub(super) fn file_url_path(path: &str) -> String {
    let path = match path
        .get(8..)
        .filter(|_| path.get(..8).is_some_and(|head| head.eq_ignore_ascii_case("\\\\?\\UNC\\")))
    {
        Some(share) => format!("\\\\{share}"),
        None => path.strip_prefix("\\\\?\\").unwrap_or(path).to_owned(),
    };
    let mut url = String::from(if path.starts_with("\\\\") { "file:" } else { "file:///" });
    for byte in path.bytes() {
        match byte {
            b'\\' | b'/' => url.push('/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b':' => {
                url.push(char::from(byte))
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

pub fn browser_arguments(arguments: &str, url: &str) -> String {
    let mut result = String::new();
    let mut placed = false;
    let mut chars = arguments.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('%', Some('1' | 'L' | 'l')) => {
                chars.next();
                result.push_str(url);
                placed = true;
            }
            ('%', Some('*')) => {
                chars.next();
            }
            _ => result.push(c),
        }
    }
    if !placed {
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(url);
    }
    result
}
