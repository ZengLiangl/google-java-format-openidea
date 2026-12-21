//! google-java-format for OpenIDEA — port of the IntelliJ plugin's core feature:
//! format Java source using the upstream google-java-format 2.0.0 all-deps jar.
//!
//! Version 2.0.0 requires JDK 21+, so the user configures `process:java` to point
//! at a Java 21+ executable. The shaded jar is embedded in this component and
//! extracted into the plugin's private directory on first format. A format
//! request pipes the document through
//! `java -jar <plugin_dir>/google-java-format-2.0.0-all-deps.jar -`
//! and turns the formatted stdout into minimal line-diff TextEdits.

use openidea_plugin::language_features::{Document, FormatOptions, LanguageFeatures};
use openidea_plugin::{Error, Invocation, Plugin, Range, TextEdit, host, register_plugin, text};
use similar::{DiffOp, TextDiff};

#[derive(Default)]
struct GoogleJavaFormat {
    classpath: Option<String>,
}

impl Plugin for GoogleJavaFormat {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, _arg: Option<&str>) -> Result<Option<String>, Error> {
        Err(Error::NotFound(id.into()))
    }
}

/// The shaded all-deps jar, extracted to `<plugin_dir>/` on first use.
/// Requires JDK 21+ (the manifest carries the required `Add-Exports` entries).
static JARS: &[(&str, &[u8])] = &[(
    "google-java-format-2.0.0-all-deps.jar",
    include_bytes!("../lib/google-java-format-2.0.0-all-deps.jar"),
)];

/// Short-lived CLI JVM tuning: cap heap reservation and stop at C1 tier to reduce startup latency.
const JVM_FLAGS: &[&str] = &["-Xms32m", "-Xmx512m", "-XX:TieredStopAtLevel=1"];

impl LanguageFeatures for GoogleJavaFormat {
    fn format(&mut self, doc: &Document, range: Option<Range>, _opts: FormatOptions) -> Result<Vec<TextEdit>, Error> {
        // Off by default: when disabled for the active project, return NotFound so
        // OpenIDEA falls back to the default Java language server formatter.
        if host::setting_bool("enabled") != Some(true) {
            return Err(Error::NotFound("google-java-format is disabled for this project".into()));
        }
        let style = host::setting_string("style").unwrap_or_else(|| "google".into());
        let max_line_length = host::setting_number("maxLineLength").map(|v| v as i64).unwrap_or(100);
        let jar = match &self.classpath {
            Some(cp) => cp.clone(),
            None => {
                let plugin_dir = host::fs::plugin_dir()?;
                let cp = ensure_jars(&plugin_dir)?;
                self.classpath = Some(cp.clone());
                cp
            }
        };
        let formatted = format_java(&jar, &doc.text, &style, max_line_length)?;
        if formatted == doc.text {
            return Ok(Vec::new());
        }
        let mut edits = diff_to_text_edits(&doc.text, &formatted);
        if let Some(sel) = range {
            let end_line = if sel.end.character == 0 && sel.end.line > sel.start.line {
                sel.end.line - 1
            } else {
                sel.end.line
            };
            edits.retain(|e| e.range.end.line >= sel.start.line && e.range.start.line <= end_line);
        }
        Ok(edits)
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    if starts.last().copied() != Some(text.len()) {
        starts.push(text.len());
    }
    starts
}

/// Computes minimal ordered, non-overlapping line-level TextEdits between `original` and `formatted`.
fn diff_to_text_edits(original: &str, formatted: &str) -> Vec<TextEdit> {
    if original == formatted {
        return Vec::new();
    }
    let diff = TextDiff::from_lines(original, formatted);
    let old_starts = line_starts(original);
    let new_slices = diff.new_slices();
    let mut edits = Vec::new();
    for op in diff.ops() {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        let (_, old_range, new_range) = op.as_tag_tuple();
        let start = text::position(original, old_starts[old_range.start]);
        let end = text::position(original, old_starts[old_range.end]);
        let new_text: String = new_slices[new_range].concat();
        edits.push(TextEdit { range: Range::new(start, end), text: new_text });
    }
    edits
}

/// Extracts embedded jars into the plugin dir root, skipping files that already exist,
/// and returns the path of the jar to launch with `java -jar` (a `dir/*` wildcard is
/// only valid for `-cp`, not `-jar`).
/// The plugin dir itself always exists and is writable without grants; write_bytes
/// does not create parent directories, so jars go directly in the root (no `lib/`).
fn ensure_jars(plugin_dir: &str) -> Result<String, Error> {
    let base = plugin_dir.trim_end_matches(['/', '\\']);
    for (name, bytes) in JARS {
        let path = format!("{base}/{name}");
        match host::fs::stat(&path) {
            Ok(_) => continue, // already extracted
            Err(Error::NotFound(_)) => host::fs::write_bytes(&path, bytes)?,
            Err(e) => return Err(e),
        }
    }
    Ok(format!("{base}/{}", JARS[0].0))
}

fn format_java(jar: &str, source: &str, style: &str, max_line_length: i64) -> Result<String, Error> {
    let mut args: Vec<String> = Vec::new();
    args.extend(JVM_FLAGS.iter().map(|s| (*s).to_owned()));
    args.push("-jar".into());
    args.push(jar.to_owned());
    // 2.0.0 CLI: --style google|aosp and --max-line-length N.
    args.push("--style".into());
    args.push(if style == "aosp" { "aosp" } else { "google" }.into());
    if max_line_length > 0 {
        args.push("--max-line-length".into());
        args.push(max_line_length.to_string());
    }
    args.push("-".into()); // read from stdin, write to stdout

    let out = host::run_process("java", &args, Some(source))?;
    if out.status.unwrap_or(-1) != 0 || out.stdout.trim().is_empty() {
        let detail = out.stderr.lines().next().unwrap_or("no output");
        return Err(Error::Failed(format!("google-java-format failed: {detail}")));
    }
    Ok(out.stdout)
}

register_plugin!(GoogleJavaFormat, language_features);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::Position;

    fn apply_edits(original: &str, edits: &[TextEdit]) -> String {
        let mut out = original.to_owned();
        for edit in edits.iter().rev() {
            let start = text::offset(original, edit.range.start).expect("valid start");
            let end = text::offset(original, edit.range.end).expect("valid end");
            out.replace_range(start..end, &edit.text);
        }
        out
    }

    #[test]
    fn embedded_jars_are_real_archives() {
        assert_eq!(JARS.len(), 1);
        for (name, bytes) in JARS {
            assert!(bytes.starts_with(b"PK"), "{name} is not a zip/jar");
            assert!(bytes.len() > 100, "{name} is empty");
        }
    }

    #[test]
    fn diff_no_changes_returns_empty() {
        assert!(diff_to_text_edits("class A {}\n", "class A {}\n").is_empty());
    }

    #[test]
    fn diff_single_and_multiple_hunks_preserve_unchanged_lines() {
        let before = "package a;\n\nclass  A{\n  int x=1;\n  int y = 2;\n  int z=3;\n}\n";
        let after = "package a;\n\nclass A {\n  int x = 1;\n  int y = 2;\n  int z = 3;\n}\n";
        let edits = diff_to_text_edits(before, after);
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].range, Range::new(Position::new(2, 0), Position::new(4, 0)));
        assert_eq!(edits[1].range, Range::new(Position::new(5, 0), Position::new(6, 0)));
        assert_eq!(apply_edits(before, &edits), after);
    }

    #[test]
    fn diff_handles_insert_delete_and_trailing_newline() {
        let before = "class A {\n  void f() {}\n}";
        let after = "import java.util.List;\n\nclass A {\n}\n";
        let edits = diff_to_text_edits(before, after);
        assert_eq!(apply_edits(before, &edits), after);
    }

    #[test]
    fn diff_handles_non_ascii_and_emoji_utf16_positions() {
        let before = "// 中文注释 😀\nclass A {\n  int x=1;\n}\n";
        let after = "// 中文注释 😀\nclass A {\n  int x = 1;\n}\n";
        let edits = diff_to_text_edits(before, after);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].range, Range::new(Position::new(2, 0), Position::new(3, 0)));
        assert_eq!(apply_edits(before, &edits), after);
    }
}