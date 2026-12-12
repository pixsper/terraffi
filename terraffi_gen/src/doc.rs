use std::fmt;
use std::fmt::Write;

use crate::TerraffiConfig;

const MAX_LINE_WIDTH: usize = 120;

/// Writes a long text as wrapped doxygen comment lines.
/// `prefix` is the full prefix for the first line (e.g. `" * "` or `" * @param name "`).
/// `continuation` is the prefix for subsequent wrapped lines (e.g. `" *   "`).
fn write_wrapped(w: &mut impl Write, prefix: &str, continuation: &str, text: &str) -> fmt::Result {
    let max_text = MAX_LINE_WIDTH - prefix.len();
    if max_text == 0 || text.len() <= max_text {
        return writeln!(w, "{prefix}{text}");
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return writeln!(w, "{prefix}");
    }

    let mut line = String::new();
    let mut first = true;
    let max_cont = MAX_LINE_WIDTH - continuation.len();

    for word in &words {
        let limit = if first { max_text } else { max_cont };
        if line.is_empty() {
            line.push_str(word);
        } else if line.len() + 1 + word.len() > limit {
            if first {
                writeln!(w, "{prefix}{line}")?;
                first = false;
            } else {
                writeln!(w, "{continuation}{line}")?;
            }
            line.clear();
            line.push_str(word);
        } else {
            line.push(' ');
            line.push_str(word);
        }
    }
    if !line.is_empty() {
        if first {
            writeln!(w, "{prefix}{line}")?;
        } else {
            writeln!(w, "{continuation}{line}")?;
        }
    }
    Ok(())
}

/// Documentation for an item which can only have a brief and description
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CDoc {
    /// The first sentence of the doc comment.
    pub brief: Option<String>,
    /// The remaining description text after the brief.
    pub description: Option<String>,
}

impl CDoc {
    /// Parses a doc from attributes, splitting into brief and description.
    /// The first sentence (ending with `.` or separated by a blank line) becomes
    /// the brief; the remaining text becomes the description.
    pub fn from_attrs(attrs: &[syn::Attribute]) -> Self {
        let raw = match extract_doc_string(attrs) {
            Some(s) => s,
            None => return Self::default(),
        };

        let mut brief = None;
        let mut description_lines: Vec<&str> = Vec::new();
        let mut found_brief = false;

        for line in raw.lines() {
            let trimmed = line.trim();

            if !found_brief {
                if trimmed.is_empty() {
                    if brief.is_some() {
                        found_brief = true;
                    }
                    continue;
                }
                if let Some(ref mut b) = brief {
                    *b = format!("{} {}", b, trimmed);
                } else {
                    brief = Some(trimmed.to_string());
                }
                if ends_sentence(trimmed) {
                    found_brief = true;
                }
            } else {
                if trimmed.is_empty() && description_lines.is_empty() {
                    continue;
                }
                description_lines.push(line);
            }
        }

        while description_lines
            .last()
            .is_some_and(|l| l.trim().is_empty())
        {
            description_lines.pop();
        }

        let description = if description_lines.is_empty() {
            None
        } else {
            Some(collapse_single_newlines(
                description_lines.join("\n").trim(),
            ))
        };

        CDoc { brief, description }
    }

    /// Builds a doc from a single block of text, used as the brief description.
    pub fn from_text(text: String) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        CDoc {
            brief: Some(text),
            description: None,
        }
    }

    /// Writes the doc as a Doxygen block comment, prefixing each line with `indent`.
    ///
    /// Rust doc links are resolved against `config` as they are written, so the comment names
    /// the C items the header declares rather than the Rust items they came from.
    ///
    /// Writes nothing when the doc is empty.
    pub fn emit_doxygen(
        &self,
        w: &mut impl Write,
        config: &TerraffiConfig,
        indent: &str,
    ) -> fmt::Result {
        if self.brief.is_none() && self.description.is_none() {
            return Ok(());
        }
        let brief = self
            .brief
            .as_ref()
            .map(|b| convert_rust_links_to_doxygen(b, config));
        let description = self
            .description
            .as_ref()
            .map(|d| convert_rust_links_to_doxygen(d, config));
        // Single-line form: /** brief */
        if description.is_none()
            && let Some(brief) = &brief
            && !brief.contains('\n')
        {
            // "{indent}/** {brief} */\n"
            let single_line_len = indent.len() + 4 + brief.len() + 4;
            if single_line_len <= MAX_LINE_WIDTH {
                return writeln!(w, "{indent}/** {brief} */");
            }
        }
        // Multi-line form
        let first_prefix = format!("{indent}/** ");
        let prefix = format!("{indent} * ");
        let cont = format!("{indent} *   ");
        let mut first_line_written = false;
        if let Some(brief) = &brief {
            write_wrapped(w, &first_prefix, &cont, brief)?;
            first_line_written = true;
        }
        if let Some(desc) = &description {
            if first_line_written {
                writeln!(w, "{indent} *")?;
            }
            let mut in_code = false;
            for (i, line) in desc.lines().enumerate() {
                let p = if !first_line_written && i == 0 {
                    &first_prefix
                } else {
                    &prefix
                };
                if is_fence(line) || in_code {
                    if is_fence(line) {
                        in_code = !in_code;
                    }
                    writeln!(w, "{}", format!("{p}{line}").trim_end())?;
                    first_line_written = true;
                } else if line.trim().is_empty() {
                    writeln!(w, "{indent} *")?;
                } else {
                    write_wrapped(w, p, &cont, line)?;
                    first_line_written = true;
                }
            }
        }
        writeln!(w, "{indent} */")
    }
}

/// A single documented parameter entry parsed from a `# Parameters` section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CParamDoc {
    /// The parameter name.
    pub name: String,
    /// The description of the parameter.
    pub description: String,
}

/// Documentation for a function, parsed from Rust doc comments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CFunctionDoc {
    /// The first sentence of the doc comment.
    pub brief: Option<String>,
    /// The remaining description text after the brief, before any `#` sections.
    pub description: Option<String>,
    /// Parameter docs parsed from a `# Parameters` section.
    pub params: Vec<CParamDoc>,
    /// Return value doc parsed from a `# Returns` section.
    pub returns: Option<String>,
}

impl CFunctionDoc {
    /// Parses a function doc from attributes, splitting into brief, description,
    /// parameters, and return value sections.
    pub fn from_attrs(attrs: &[syn::Attribute]) -> Self {
        let raw = match extract_doc_string(attrs) {
            Some(s) => s,
            None => return Self::default(),
        };

        let mut brief = None;
        let mut description_lines: Vec<&str> = Vec::new();
        let mut params: Vec<CParamDoc> = Vec::new();
        let mut returns_lines: Vec<&str> = Vec::new();

        #[derive(PartialEq)]
        enum Section {
            Body,
            Params,
            Returns,
            Other,
        }

        let mut current_section = Section::Body;
        let mut found_brief = false;

        for line in raw.lines() {
            let trimmed = line.trim();

            // Detect section headers
            if let Some(header) = trimmed.strip_prefix("# ") {
                let header_lower = header.trim().to_lowercase();
                match header_lower.as_str() {
                    "parameters" | "params" | "arguments" | "args" => {
                        current_section = Section::Params;
                        continue;
                    }
                    "returns" | "return" | "return value" => {
                        current_section = Section::Returns;
                        continue;
                    }
                    _ => {
                        current_section = Section::Other;
                        continue;
                    }
                }
            }

            match current_section {
                Section::Body => {
                    if !found_brief {
                        if trimmed.is_empty() {
                            if brief.is_some() {
                                found_brief = true;
                            }
                            continue;
                        }
                        if let Some(ref mut b) = brief {
                            *b = format!("{} {}", b, trimmed);
                        } else {
                            brief = Some(trimmed.to_string());
                        }
                        if ends_sentence(trimmed) {
                            found_brief = true;
                        }
                    } else {
                        if trimmed.is_empty() && description_lines.is_empty() {
                            continue;
                        }
                        description_lines.push(line);
                    }
                }
                Section::Params => {
                    if let Some(rest) = trimmed.strip_prefix("- `")
                        && let Some(colon_pos) = rest.find("`:")
                    {
                        let name = rest[..colon_pos].to_string();
                        let desc = rest[colon_pos + 2..].trim().to_string();
                        params.push(CParamDoc {
                            name,
                            description: desc,
                        });
                    }
                }
                Section::Returns => {
                    if !trimmed.is_empty() || !returns_lines.is_empty() {
                        returns_lines.push(trimmed);
                    }
                }
                Section::Other => {}
            }
        }

        while description_lines
            .last()
            .is_some_and(|l| l.trim().is_empty())
        {
            description_lines.pop();
        }

        let description = if description_lines.is_empty() {
            None
        } else {
            Some(collapse_single_newlines(
                description_lines.join("\n").trim(),
            ))
        };

        while returns_lines.last().is_some_and(|l| l.is_empty()) {
            returns_lines.pop();
        }

        let returns = if returns_lines.is_empty() {
            None
        } else {
            Some(collapse_single_newlines(returns_lines.join("\n").trim()))
        };

        CFunctionDoc {
            brief,
            description,
            params,
            returns,
        }
    }

    /// Writes the doc as a Doxygen block comment, including an `@param` entry for
    /// each of `params` and an `@return` entry where the function returns a value.
    ///
    /// Rust doc links are resolved against `config` as they are written, so the comment names
    /// the C items the header declares rather than the Rust items they came from.
    pub fn emit_doxygen(
        &self,
        w: &mut impl Write,
        config: &TerraffiConfig,
        params: &[(&str, &Option<String>)],
    ) -> fmt::Result {
        if self.brief.is_none()
            && self.description.is_none()
            && self.params.is_empty()
            && self.returns.is_none()
        {
            return Ok(());
        }
        let first_prefix = "/** ";
        let prefix = " * ";
        let cont = " *   ";
        let brief = self
            .brief
            .as_ref()
            .map(|b| convert_rust_links_to_doxygen(b, config));
        let description = self
            .description
            .as_ref()
            .map(|d| convert_rust_links_to_doxygen(d, config));
        let mut first_line_written = false;
        if let Some(brief) = &brief {
            write_wrapped(w, first_prefix, cont, brief)?;
            first_line_written = true;
        }
        if let Some(desc) = &description {
            if first_line_written {
                w.write_str(" *\n")?;
            }
            let mut in_code = false;
            for (i, line) in desc.lines().enumerate() {
                let p = if !first_line_written && i == 0 {
                    first_prefix
                } else {
                    prefix
                };
                if is_fence(line) || in_code {
                    if is_fence(line) {
                        in_code = !in_code;
                    }
                    writeln!(w, "{}", format!("{p}{line}").trim_end())?;
                    first_line_written = true;
                } else if line.trim().is_empty() {
                    w.write_str(" *\n")?;
                } else {
                    write_wrapped(w, p, cont, line)?;
                    first_line_written = true;
                }
            }
        }
        if !params.is_empty() {
            let has_any_doc = params.iter().any(|(_, d)| d.is_some());
            if has_any_doc {
                if first_line_written {
                    w.write_str(" *\n")?;
                }
                for (j, (name, d)) in params.iter().enumerate() {
                    if let Some(d) = d {
                        let d = &convert_rust_links_to_doxygen(d, config);
                        let p = if !first_line_written && j == 0 {
                            format!("/** @param {name} ")
                        } else {
                            format!(" * @param {name} ")
                        };
                        write_wrapped(w, &p, cont, d)?;
                        first_line_written = true;
                    }
                }
            }
        }
        if let Some(ret) = &self.returns {
            let ret = &convert_rust_links_to_doxygen(ret, config);
            if first_line_written {
                w.write_str(" *\n")?;
            }
            let p = if !first_line_written {
                "/** @return "
            } else {
                " * @return "
            };
            write_wrapped(w, p, cont, ret)?;
        }
        w.write_str(" */\n")
    }
}

/// Whether a doc line opens or closes a fenced code block.
fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

/// Whether a doc line starts a Markdown list item: `- `, `* ` or a number followed by `. `.
/// Whether a doc line ends a sentence: it ends with a full stop that is not part of an
/// abbreviation such as "e.g." or "i.e.", whose last word holds a full stop of its own.
fn ends_sentence(line: &str) -> bool {
    let Some(word) = line.split_whitespace().last() else {
        return false;
    };
    word.strip_suffix('.')
        .is_some_and(|stem| !stem.contains('.'))
}

fn is_list_item(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with("- ") || line.starts_with("* ") {
        return true;
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && line[digits..].starts_with(". ")
}

/// Collapses single line breaks into spaces, preserving double line breaks
/// (paragraph separators). Each Markdown list item starts a line of its own, and the lines that
/// continue it are joined to it. Fenced code blocks are kept line for line, as written.
fn collapse_single_newlines(text: &str) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    let flush = |paragraph: &mut Vec<String>, blocks: &mut Vec<String>| {
        if !paragraph.is_empty() {
            blocks.push(paragraph.join("\n"));
            paragraph.clear();
        }
    };
    for line in text.lines() {
        if let Some(lines) = code.as_mut() {
            lines.push(line.trim_end());
            if is_fence(line) {
                blocks.push(lines.join("\n"));
                code = None;
            }
        } else if is_fence(line) {
            flush(&mut paragraph, &mut blocks);
            code = Some(vec![line.trim()]);
        } else if line.trim().is_empty() {
            flush(&mut paragraph, &mut blocks);
        } else if is_list_item(line) || paragraph.is_empty() {
            paragraph.push(line.trim().to_string());
        } else if let Some(last) = paragraph.last_mut() {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    if let Some(lines) = code {
        blocks.push(lines.join("\n"));
    }
    flush(&mut paragraph, &mut blocks);
    blocks.join("\n\n")
}

/// Extracts the raw doc string from `#[doc = "..."]` attributes, joining
/// multiple doc lines with newlines and stripping leading whitespace uniformly.
fn extract_doc_string(attrs: &[syn::Attribute]) -> Option<String> {
    let lines: Vec<String> = attrs
        .iter()
        .filter_map(|attr| {
            if !attr.path().is_ident("doc") {
                return None;
            }
            if let syn::Meta::NameValue(nv) = &attr.meta
                && let syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) = &nv.value
            {
                return Some(s.value());
            }
            None
        })
        .collect();

    if lines.is_empty() {
        return None;
    }

    // Each doc line typically has a leading space from `/// text` → `#[doc = " text"]`
    let joined: String = lines
        .iter()
        .map(|l| {
            if let Some(stripped) = l.strip_prefix(' ') {
                stripped
            } else {
                l.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let trimmed = joined.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Rewrites Rust intra-doc links as Doxygen cross-references naming the generated C items.
///
/// Doc comments are written against Rust names, which mean nothing to a C reader; `config`
/// maps those to the names the header declares. A link the header declares nothing for is
/// written as its plain text, so no `@ref` names an item the reader cannot find.
///
/// - `` [`Foo`] `` → `@ref mica_foo_t`
/// - `` [`Foo::Bar`] `` → `@ref MICA_FOO_BAR`
/// - `` [`Foo`](crate::module::Foo) `` → `@ref mica_foo_t`
/// - `[the widget](crate::module::Foo)` → `the widget (@ref mica_foo_t)`
///
/// Square brackets that do not form one of those shapes — `float x[4]` in a code span, say —
/// are left exactly as written.
fn convert_rust_links_to_doxygen(text: &str, config: &TerraffiConfig) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(open) = rest.find('[') {
        result.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];

        let Some(close) = after_open.find(']') else {
            result.push_str(&rest[open..]);
            return result;
        };
        let label = &after_open[..close];
        let mut after_link = &after_open[close + 1..];

        // An explicit target in parentheses: `[label](path)`. Rust writes the path bare, but
        // accept it backticked too.
        let mut target = None;
        if let Some(tail) = after_link.strip_prefix('(')
            && let Some(end) = tail.find(')')
        {
            target = Some(tail[..end].trim().trim_matches('`'));
            after_link = &tail[end + 1..];
        }

        let is_code_label = label.len() >= 2 && label.starts_with('`') && label.ends_with('`');

        // Neither a code span nor a link with a target, so this is not a doc link at all.
        if !is_code_label && target.is_none() {
            result.push('[');
            rest = after_open;
            continue;
        }

        let label_path = label.trim_matches('`');

        // A code-span label names the item precisely, so prefer it; an explicit target is
        // usually the same item reached by a longer path.
        let resolved = if is_code_label {
            config
                .lookup_doc_symbol(label_path)
                .or_else(|| target.and_then(|t| config.lookup_doc_symbol(t)))
        } else {
            target.and_then(|t| config.lookup_doc_symbol(t))
        };

        match resolved {
            Some(name) if is_code_label => {
                result.push_str("@ref ");
                result.push_str(&name);
            }
            Some(name) => {
                result.push_str(label);
                result.push_str(" (@ref ");
                result.push_str(&name);
                result.push(')');
            }
            None => result.push_str(label_path),
        }
        rest = after_link;
    }

    result.push_str(rest);
    result
}

#[cfg(test)]
mod collapse_tests {
    use super::collapse_single_newlines;

    #[test]
    fn list_items_keep_lines_of_their_own() {
        let text = "Says where it goes:\n- the first item,\n  which continues\n- the second item\n\nA new paragraph\nthat continues.";
        assert_eq!(
            collapse_single_newlines(text),
            "Says where it goes:\n- the first item, which continues\n- the second item\n\nA new paragraph that continues."
        );
    }

    #[test]
    fn abbreviations_do_not_end_the_brief() {
        let attrs: Vec<syn::Attribute> = vec![
            syn::parse_quote!(#[doc = " Mirrors an outside source (e.g."]),
            syn::parse_quote!(#[doc = " a registry) as a whole."]),
            syn::parse_quote!(#[doc = " More detail."]),
        ];
        let doc = super::CDoc::from_attrs(&attrs);
        assert_eq!(
            doc.brief.as_deref(),
            Some("Mirrors an outside source (e.g. a registry) as a whole.")
        );
        assert_eq!(doc.description.as_deref(), Some("More detail."));
    }

    #[test]
    fn numbered_items_keep_lines_of_their_own() {
        let text = "Steps:\n1. first\n2. second";
        assert_eq!(
            collapse_single_newlines(text),
            "Steps:\n1. first\n2. second"
        );
    }
}
