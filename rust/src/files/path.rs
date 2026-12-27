//! Paths as the original engine handles them (`FileFinder`): plain strings with
//! '/' between the parts. A back slash is the same as a slash everywhere.
//!
//! The original also takes the back slash of the game's encoding for a slash.
//! That is '\\' in every encoding it supports, so nothing is left of it here.

fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

/// Splits a namespace such as `content://` from the path.
fn split_namespace(path: &str) -> (&str, &str) {
    path.split_at(path.find("://").map_or(0, |at| at + 3))
}

/// Appends `name` to the folder `dir` (`MakePath`).
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || name.is_empty() || dir.ends_with('/') {
        slashes(&[dir, name].concat())
    } else {
        slashes(&[dir, "/", name].concat())
    }
}

/// The path without "." and ".." (`MakeCanonical`). A ".." that leaves the
/// top folder is ignored.
pub fn canonical(path: &str) -> String {
    let (namespace, path) = split_namespace(path);
    let mut parts = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let mut result = String::with_capacity(namespace.len() + path.len() + 1);
    result.push_str(namespace);
    // Only a slash counts here, not a back slash.
    if path.starts_with('/') {
        result.push('/');
    }
    result.push_str(&parts.join("/"));
    // The root of a drive keeps its slash.
    if path.ends_with(":/") {
        result.push('/');
    }
    result
}

/// A path for a file below a folder, from a name that a game can choose freely: without anything
/// that would lead out of the folder, and whether it tried to.
pub fn below(path: &str) -> (String, bool) {
    let path = path.split('\0').next().unwrap_or_default();
    let mut parts = Vec::new();
    let mut has_left = false;
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => has_left |= parts.pop().is_none(),
            _ => parts.push(part),
        }
    }
    (parts.join("/"), has_left)
}

/// Whether a path below a folder leads out of it, also when something stands behind a NUL
pub fn leaves(path: &str) -> bool {
    below(&path.replace('\0', "")).1
}

/// All folders on the way to a path and the path itself (`SplitPathPrefixes`):
/// "/a", "/a/b" and "/a/b/c" for "/a/b/c".
pub fn prefixes(path: &str) -> Vec<String> {
    let (namespace, path) = split_namespace(path);
    let mut current = namespace.to_owned();
    if path.starts_with('/') {
        current.push('/');
    }
    let mut result = Vec::new();
    if !namespace.is_empty() {
        result.push(namespace.to_owned());
    }
    let mut first = true;
    for part in path.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if !first {
            current.push('/');
        }
        first = false;
        current.push_str(part);
        result.push(current.clone());
    }
    if path.ends_with('/')
        && !first
        && let Some(last) = result.last_mut()
    {
        last.push('/');
    }
    result
}

/// Splits a path into folder and file name (`GetPathAndFilename`).
pub fn split(path: &str) -> (String, String) {
    let path = slashes(path);
    let Some(last) = path.rfind('/') else {
        return (String::new(), path);
    };
    // The slash of a root ("/" or "C:/") belongs to the folder.
    let is_root = path.find('/') == Some(last) && (last == 0 || path[..last].ends_with(':'));
    let dir_end = if is_root { last + 1 } else { last };
    (path[..dir_end].to_owned(), path[last + 1..].to_owned())
}

/// The part of `path` below `folder`, or `path` when it is somewhere else
/// (`GetPathInsidePath`).
pub fn inside<'a>(folder: &str, path: &'a str) -> &'a str {
    match path.strip_prefix(folder) {
        Some(rest) => rest.strip_prefix(['/', '\\']).unwrap_or(rest),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_uses_slashes_only() {
        assert_eq!(join("Picture", "a\\b.png"), "Picture/a/b.png");
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("", "a"), "a");
        assert_eq!(join("a", ""), "a");
    }

    #[test]
    fn below_never_leaves_the_folder() {
        let inside = |path: &str| (path.to_owned(), false);
        let outside = |path: &str| (path.to_owned(), true);
        assert_eq!(below("Text/a/b.txt"), inside("Text/a/b.txt"));
        assert_eq!(below("Text/../Other\\x"), inside("Other/x"));
        assert_eq!(below("Text/../../..\\..//x"), outside("x"));
        assert_eq!(below("/etc/x"), inside("etc/x"));
        assert_eq!(below("Text/../../x://../../y"), outside("y"));
        assert_eq!(below("Text/a\0/../b"), inside("Text/a"));
        assert_eq!(below(".."), outside(""));
        assert!(leaves("Text/a\0/../../../b") && !leaves("Text/a\0/../../b"));
    }

    #[test]
    fn canonical_removes_dots() {
        assert_eq!(canonical("a/./b\\..//c/"), "a/c");
        assert_eq!(canonical("../../a"), "a");
        assert_eq!(canonical("/../a"), "/a");
        assert_eq!(canonical("C:/"), "C:/");
        assert_eq!(canonical("content://x/../y"), "content://y");
        assert_eq!(canonical(""), "");
    }

    #[test]
    fn prefixes_build_up_the_path() {
        assert_eq!(prefixes("/a/b/c"), ["/a", "/a/b", "/a/b/c"]);
        assert_eq!(prefixes("a/./b/"), ["a", "a/b/"]);
        assert_eq!(prefixes("ns://a/b"), ["ns://", "ns://a", "ns://a/b"]);
        assert!(prefixes("/").is_empty());
    }

    #[test]
    fn split_keeps_the_slash_of_a_root() {
        let owned = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(split("a/b\\c"), owned("a/b", "c"));
        assert_eq!(split("/a"), owned("/", "a"));
        assert_eq!(split("C:/a"), owned("C:/", "a"));
        assert_eq!(split("a"), owned("", "a"));
    }
}
