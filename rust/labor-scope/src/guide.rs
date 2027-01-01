//! The guide to the Labor and the Scope, for an AI program that helps someone with them. Each
//! `## key: Title` in it starts a topic.

const TEXT: &str = include_str!("guide.md");

pub struct Topic {
    pub key: &'static str,
    pub title: &'static str,
    /// Without its heading.
    pub text: &'static str,
}

/// What comes before the first topic.
pub fn overview() -> &'static str {
    TEXT.split("\n## ").next().unwrap_or(TEXT).trim()
}

pub fn topics() -> impl Iterator<Item = Topic> {
    TEXT.split("\n## ").skip(1).map(|part| {
        let (heading, text) = part.split_once('\n').unwrap_or((part, ""));
        let (key, title) = heading.split_once(':').unwrap_or((heading, heading));
        Topic { key: key.trim(), title: title.trim(), text: text.trim() }
    })
}

/// The keys in one line.
pub fn keys() -> String {
    topics().map(|topic| topic.key).collect::<Vec<_>>().join(", ")
}

/// The overview and the list of topics.
pub fn contents() -> String {
    let topics = topics().map(|Topic { key, title, .. }| format!("- {key}: {title}\n"));
    format!("{}\n\n## Topics\n\n{}", overview(), topics.collect::<String>())
}

/// One topic, or else [`contents`]. An unknown one is an error that names them all.
pub fn read(topic: Option<&str>) -> Result<String, String> {
    let Some(wanted) = topic.map(str::trim).filter(|topic| !topic.is_empty()) else {
        return Ok(contents());
    };
    let found = topics().find(|topic| topic.key.eq_ignore_ascii_case(wanted));
    found
        .map(|Topic { title, text, .. }| format!("# {title}\n\n{text}\n"))
        .ok_or_else(|| format!("{wanted}: unknown. The topics of the guide: {}", keys()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// For any text in the file.
    #[test]
    fn every_topic_can_be_read() {
        let contents = read(None).unwrap();
        assert!(!overview().is_empty() && contents.starts_with(overview()));
        assert!(!TEXT.starts_with("## "), "the overview comes first");
        let keys: Vec<_> = topics().map(|topic| topic.key).collect();
        assert!(!keys.is_empty());
        for Topic { key, title, text } in topics() {
            let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            assert!(!key.is_empty() && key.chars().all(plain), "{key}: goes into an address");
            assert!(title != key && !title.is_empty() && !text.is_empty(), "{key}");
            assert_eq!(keys.iter().filter(|&&other| other == key).count(), 1, "{key}");
            assert!(contents.contains(&format!("- {key}: {title}\n")));
            assert!(read(Some(key)).unwrap().contains(text));
        }
        let unknown = read(Some("nothing")).unwrap_err();
        assert!(keys.iter().all(|key| unknown.contains(key)), "{unknown}");
    }
}
