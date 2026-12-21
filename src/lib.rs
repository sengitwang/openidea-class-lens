#![allow(dead_code)]
//! ClassLens — read and decompile Java `.class` files inside the IDE.
//!
//! The plugin parses the class file itself (no external decompiler, no
//! build step, no language server): the constant pool, the declarations, the
//! annotations and the bytecode of every method. The result opens in a
//! read-only editor tab with Java syntax highlighting.
//!
//! Entry points:
//!   * the project view's context menu on a `.class` file,
//!   * the command palette ("ClassLens: Decompile Class File"),
//!   * the editor context menu of a `.class` file that is already open.

use openidea_plugin::{host, ContentTab, Error, Invocation, Plugin};

pub mod classfile;
pub mod opcode;
pub mod render;

use render::Options;
/// The plugin.
#[derive(Default)]
pub struct ClassLens;

impl Plugin for ClassLens {
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "decompile" => decompile(ctx, arg, Options::default()),
            "decompile.source" => decompile(
                ctx,
                arg,
                Options {
                    show_bytecode: false,
                    show_strings: false,
                    show_exceptions: false,
                },
            ),
            "decompile.strings" => decompile(
                ctx,
                arg,
                Options {
                    show_bytecode: true,
                    show_strings: true,
                    show_exceptions: false,
                },
            ),
            other => Err(Error::NotFound(format!("command {other}"))),
        }
    }
}

/// The commands the plugin contributes, with their titles.
pub const COMMANDS: &[(&str, &str)] = &[
    ("decompile", "Decompile Class File"),
    ("decompile.source", "Show Class Declarations Only"),
    ("decompile.strings", "Show Class With String Constants"),
];

/// Decompiles the class file the user picked and shows it in a tab.
fn decompile(ctx: &Invocation, arg: Option<&str>, options: Options) -> Result<Option<String>, Error> {
    let path = match pick_class_file(ctx, arg)? {
        Some(path) => path,
        None => {
            return Err(Error::Failed(
                "Pick a .class file in the project view first".into(),
            ))
        }
    };

    let project = ctx
        .project()
        .ok_or_else(|| Error::Failed("No project is open".into()))?;
    let bytes = project
        .read_bytes(&path)
        .map_err(|e| Error::Failed(format!("Cannot read {}: {e}", short_name(&path))))?;

    let class = classfile::parse(&bytes)
        .map_err(|e| Error::Failed(format!("{} is not a valid class file: {e}", short_name(&path))))?;

    let text = render::render(&class, options);
    let simple = short_name(&path);

    let tab = ContentTab {
        key: format!("class-lens:{path}"),
        title: format!("{simple} — decompiled"),
        file_name: Some(format!("{simple}.java")),
        language: Some("java".into()),
        content: text,
        read_only: true,
        actions: Vec::new(),
    };

    host::open_content_tab(&tab)?;
    Ok(Some(format!(
        "Decompiled {} ({} bytes)",
        class.class_name(),
        bytes.len()
    )))
}

/// The class file the command should work on.
fn pick_class_file(ctx: &Invocation, arg: Option<&str>) -> Result<Option<String>, Error> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(arg) = arg {
        candidates.push(arg.to_string());
    }
    candidates.extend(ctx.selected_paths());

    for candidate in &candidates {
        if candidate.to_ascii_lowercase().ends_with(".class") {
            return Ok(Some(candidate.clone()));
        }
    }

    // A jar or a zip was picked: say so, instead of failing silently.
    for candidate in &candidates {
        let lower = candidate.to_ascii_lowercase();
        if lower.ends_with(".jar") || lower.ends_with(".zip") {
            return Err(Error::Failed(format!(
                "{} is an archive. Open the .class file inside it first.",
                short_name(candidate)
            )));
        }
    }

    Ok(None)
}

/// The file name without its directories.
fn short_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// A summary of the class, used by the tests.
#[cfg(test)]
fn summarize(class: &classfile::ClassFile) -> String {
    format!(
        "{} methods={} fields={} pool={}",
        class.class_name(),
        class.methods.len(),
        class.fields.len(),
        class.pool.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_name_takes_the_file_name() {
        assert_eq!(short_name("C:/tmp/a/Demo.class"), "Demo.class");
        assert_eq!(short_name("Demo.class"), "Demo.class");
    }
}

openidea_plugin::register_plugin!(ClassLens);
