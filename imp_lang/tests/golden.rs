//! # Golden-file tests
//!
//! Every directory `tests/<phase>/` (the lowercase `-b` name) holds cases: `<case>.imp` with
//! exactly one of `<case>.out` (compilation stops at `<phase>` without errors; the file holds
//! fragments of the `show` text) or `<case>.err` (compilation fails at or before `<phase>`; the
//! file holds the diagnostic summary). See `doc/testing.md` for the format.
//!
//! **Runs:** `cargo test -p imp_lang --test golden`; `IMP_CASE=<phase>/<substr>` limits the run.
//! **Establishes:** every case is compiled with `validate` on; a validator failure, a panic,
//! a wrong expected-file kind, or a mismatch fails that case only; all failures are reported
//! before the test fails.
//!
//! ## Implementation
//!
//! `mod pattern` compiles each expected line into a `fancy_regex` (literals escaped, `{{re}}`,
//! `{{$N:re}}` as a named group, `{{$N}}` as `\k<N>` or the captured text) and matches `.out`
//! fragments in order without revisiting, and `.err` line by line.

mod pattern {
    //! The expected-file matcher. Every expected line is whitespace-normalised, split into
    //! literal text and `{{ }}` patterns, and compiled to a regex when it is tried, because
    //! `{{$N}}` depends on the captures bound so far.

    use fancy_regex::{Regex, escape};
    use std::collections::{HashMap, HashSet};

    /// One piece of an expected line.
    enum Seg {
        /// Literal text, matched verbatim.
        Lit(String),
        /// `{{re}}`.
        Re(String),
        /// `{{$N:re}}`: name and regex.
        Cap(String, String),
        /// `{{$N}}`.
        Use(String),
    }

    /// A non-blank expected line.
    struct Line {
        /// 1-based line number in the expected file.
        no: usize,
        /// The normalised text.
        text: String,
        segs: Vec<Seg>,
    }

    /// Captured texts, by name.
    type Bindings = HashMap<String, String>;

    /// Trims, and collapses every run of whitespace to one space.
    fn normalise(s: &str) -> String {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn valid_name(n: &str) -> bool {
        let mut cs = n.chars();
        matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
            && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    /// Splits a normalised line into segments. A pattern runs from `{{` to the first `}}`.
    fn parse_segs(text: &str) -> Result<Vec<Seg>, String> {
        let mut segs = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find("{{") {
            if i > 0 {
                segs.push(Seg::Lit(rest[..i].to_string()));
            }
            let after = &rest[i + 2..];
            let j = after.find("}}").ok_or("unterminated `{{`")?;
            segs.push(parse_pattern(after[..j].trim())?);
            rest = &after[j + 2..];
        }
        if !rest.is_empty() {
            segs.push(Seg::Lit(rest.to_string()));
        }
        Ok(segs)
    }

    /// Parses the trimmed text between `{{` and `}}`.
    fn parse_pattern(inner: &str) -> Result<Seg, String> {
        let Some(body) = inner.strip_prefix('$') else {
            return Ok(Seg::Re(inner.to_string()));
        };
        if body.starts_with(char::is_whitespace) {
            return Err("whitespace after `$`".to_string());
        }
        let (name, re) = match body.split_once(':') {
            Some((n, re)) => (n.trim(), Some(re.trim())),
            None => (body.trim(), None),
        };
        if !valid_name(name) {
            return Err(format!("bad capture name `{name}`"));
        }
        Ok(match re {
            Some(re) => Seg::Cap(name.to_string(), re.to_string()),
            None => Seg::Use(name.to_string()),
        })
    }

    /// Compiles a line. `{{$N}}` is `\k<N>` when `N` is bound earlier on the line, and the
    /// escaped text from `bindings` otherwise.
    fn build(segs: &[Seg], bindings: &Bindings, anchored: bool) -> Result<Regex, String> {
        let mut re = String::new();
        let mut local = HashSet::new();
        for seg in segs {
            match seg {
                Seg::Lit(t) => re.push_str(&escape(t)),
                Seg::Re(r) => re.push_str(&format!("(?:{r})")),
                Seg::Cap(n, r) => {
                    local.insert(n.as_str());
                    re.push_str(&format!("(?P<{n}>{r})"));
                }
                Seg::Use(n) if local.contains(n.as_str()) => re.push_str(&format!("\\k<{n}>")),
                Seg::Use(n) => match bindings.get(n) {
                    Some(t) => re.push_str(&escape(t)),
                    None => return Err(format!("`${n}` is used before it is defined")),
                },
            }
        }
        if anchored {
            re = format!("^(?:{re})$");
        }
        Regex::new(&re).map_err(|e| format!("invalid regex `{re}`: {e}"))
    }

    /// Parses the expected file into fragments (maximal runs of non-blank lines), and checks
    /// every line statically: pattern syntax, one definition per capture name, no use before
    /// definition, and that the regex compiles.
    fn parse_expected(expected: &str) -> Result<Vec<Vec<Line>>, String> {
        let mut frags: Vec<Vec<Line>> = Vec::new();
        let mut open = false;
        let mut defined = Bindings::new();
        for (i, raw) in expected.lines().enumerate() {
            let no = i + 1;
            if raw.trim().is_empty() {
                open = false;
                continue;
            }
            let text = normalise(raw);
            let at = |e: String| format!("line {no}: {e}");
            let segs = parse_segs(&text).map_err(at)?;
            let mut names = Vec::new();
            for seg in &segs {
                if let Seg::Cap(n, _) = seg {
                    if defined.contains_key(n) || names.contains(n) {
                        return Err(at(format!("`${n}` is defined twice")));
                    }
                    names.push(n.clone());
                }
            }
            build(&segs, &defined, false).map_err(at)?;
            defined.extend(names.into_iter().map(|n| (n, String::new())));
            if !open {
                frags.push(Vec::new());
                open = true;
            }
            frags.last_mut().unwrap().push(Line { no, text, segs });
        }
        Ok(frags)
    }

    /// Matches `line` against `text`, leftmost, adding its captures to `bindings` on success.
    fn try_line(
        line: &Line,
        text: &str,
        bindings: &mut Bindings,
        anchored: bool,
    ) -> Result<bool, String> {
        let re = build(&line.segs, bindings, anchored)?;
        let caps = re
            .captures(text)
            .map_err(|e| format!("line {}: {e}", line.no))?;
        let Some(caps) = caps else {
            return Ok(false);
        };
        for seg in &line.segs {
            if let Seg::Cap(n, _) = seg {
                if let Some(m) = caps.name(n) {
                    bindings.insert(n.clone(), m.as_str().to_string());
                }
            }
        }
        Ok(true)
    }

    fn numbered(lines: &[String]) -> String {
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{:>4} | {l}\n", i + 1))
            .collect()
    }

    /// Matches `.out` fragments against the actual text, in order, without revisiting.
    ///
    /// Each fragment matches at the first start (from the cursor) where each of its lines
    /// matches somewhere in the consecutive output lines.
    pub fn match_out(expected: &str, actual: &str) -> Result<(), String> {
        let frags = parse_expected(expected).map_err(|e| format!("invalid expected file: {e}"))?;
        if frags.is_empty() {
            return Err("invalid expected file: no fragments, so it checks nothing".into());
        }
        let out: Vec<String> = actual.lines().map(normalise).collect();
        let mut cursor = 0;
        let mut bindings = Bindings::new();
        for (fi, frag) in frags.iter().enumerate() {
            let k = frag.len();
            let mut best = (0, cursor); // (lines matched, start)
            let mut found = None;
            if out.len() >= k {
                for s in cursor..=out.len() - k {
                    let mut b = bindings.clone();
                    let mut n = 0;
                    while n < k && try_line(&frag[n], &out[s + n], &mut b, false)? {
                        n += 1;
                    }
                    if n == k {
                        found = Some((s, b));
                        break;
                    }
                    if n > best.0 {
                        best = (n, s);
                    }
                }
            }
            let Some((s, b)) = found else {
                let text: Vec<_> = frag.iter().map(|l| format!("  {}", l.text)).collect();
                let unmatched = &frag[best.0];
                return Err(format!(
                    "fragment {} (expected lines {}-{}) not found from output line {}:\n{}\n\
                     best start: output line {}, {} of {} lines matched; \
                     first unmatched: expected line {} `{}`\n\
                     actual output:\n{}",
                    fi + 1,
                    frag[0].no,
                    frag[k - 1].no,
                    cursor + 1,
                    text.join("\n"),
                    best.1 + 1,
                    best.0,
                    k,
                    unmatched.no,
                    unmatched.text,
                    numbered(&out),
                ));
            };
            bindings = b;
            cursor = s + k;
        }
        Ok(())
    }

    /// Matches a `.err` file against the diagnostic summary: blank lines are dropped on both
    /// sides, the line counts are equal, and each line matches in full.
    pub fn match_err(expected: &str, actual: &str) -> Result<(), String> {
        let exp: Vec<Line> = parse_expected(expected)
            .map_err(|e| format!("invalid expected file: {e}"))?
            .into_iter()
            .flatten()
            .collect();
        let out: Vec<String> = actual
            .lines()
            .map(normalise)
            .filter(|l| !l.is_empty())
            .collect();
        if exp.len() != out.len() {
            return Err(format!(
                "expected {} lines, got {}\nactual summary:\n{}",
                exp.len(),
                out.len(),
                numbered(&out)
            ));
        }
        let mut bindings = Bindings::new();
        for (line, text) in exp.iter().zip(&out) {
            if !try_line(line, text, &mut bindings, true)? {
                return Err(format!(
                    "expected line {} `{}` does not match `{text}`\nactual summary:\n{}",
                    line.no,
                    line.text,
                    numbered(&out)
                ));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn err_of(r: Result<(), String>) -> String {
            r.expect_err("expected a failure")
        }

        #[test]
        fn literal_substring_matches() {
            assert!(match_out("b c", "a b c d").is_ok());
            assert!(match_out("x", "a b").is_err());
        }

        #[test]
        fn whitespace_is_normalised_on_both_sides() {
            assert!(match_out("a   b", "  a b  ").is_ok());
            assert!(match_out("a b", "a\t\tb").is_ok());
        }

        #[test]
        fn double_brackets_are_literal() {
            assert!(match_out("[[1, 2], [3]]", "let x = [[1, 2], [3]];").is_ok());
            assert!(match_out("[[1]]", "[1]").is_err());
        }

        #[test]
        fn regex_pattern() {
            assert!(match_out("x{{[0-9]+}}y", "x42y").is_ok());
            assert!(match_out("x{{[0-9]+}}y", "xay").is_err());
        }

        #[test]
        fn leading_space_needs_an_escape() {
            assert!(match_out("a{{\\x20}}b", "a b").is_ok());
        }

        #[test]
        fn capture_used_on_the_same_line() {
            assert!(match_out("{{$A:[a-z]+}} = {{$A}}", "foo = foo").is_ok());
            assert!(match_out("{{$A:[a-z]+}} = {{$A}}", "foo = bar").is_err());
        }

        #[test]
        fn capture_used_on_a_later_line() {
            let e = "let {{$N:_t[0-9]+}}\nuse {{$N}}";
            assert!(match_out(e, "let _t1\nuse _t1").is_ok());
            assert!(match_out(e, "let _t1\nuse _t2").is_err());
        }

        #[test]
        fn capture_is_kept_across_fragments() {
            let e = "let {{$N:_t[0-9]+}}\n\nuse {{$N}}";
            assert!(match_out(e, "let _t1\nuse _t1").is_ok());
            assert!(match_out(e, "let _t1\nuse _t2").is_err());
        }

        #[test]
        fn rebinding_is_a_case_error() {
            let e = err_of(match_out("{{$A:a}}\n\n{{$A:b}}", "a b"));
            assert!(e.contains("line 3") && e.contains("defined twice"), "{e}");
            let e = err_of(match_out("{{$A:a}} {{$A:b}}", "a b"));
            assert!(e.contains("defined twice"), "{e}");
        }

        #[test]
        fn use_before_bind_is_a_case_error() {
            let e = err_of(match_out("{{$A}} {{$A:x}}", "x x"));
            assert!(
                e.contains("line 1") && e.contains("before it is defined"),
                "{e}"
            );
            assert!(match_out("{{$A}}", "x").is_err());
        }

        #[test]
        fn malformed_patterns_are_case_errors() {
            let e = err_of(match_out("a {{b", ""));
            assert!(e.contains("line 1") && e.contains("unterminated"), "{e}");
            let e = err_of(match_out("ok\n\n{{$1x:a}}", ""));
            assert!(
                e.contains("line 3") && e.contains("bad capture name"),
                "{e}"
            );
            let e = err_of(match_out("a\n\n{{$ A}}", ""));
            assert!(
                e.contains("line 3") && e.contains("whitespace after `$`"),
                "{e}"
            );
            let e = err_of(match_out("{{$ A:x}}", ""));
            assert!(
                e.contains("line 1") && e.contains("whitespace after `$`"),
                "{e}"
            );
            let e = err_of(match_out("{{(}}", ""));
            assert!(e.contains("line 1") && e.contains("invalid regex"), "{e}");
        }

        #[test]
        fn spaces_inside_braces_are_trimmed() {
            assert!(match_out("{{ $N : [a-z]+ }} {{ $N }}", "ab ab").is_ok());
        }

        #[test]
        fn fragments_match_in_order() {
            assert!(match_out("a\n\nb", "a\nb").is_ok());
            assert!(match_out("b\n\na", "a\nb").is_err());
        }

        #[test]
        fn fragment_lines_are_consecutive() {
            assert!(match_out("a\nb", "a\nb").is_ok());
            assert!(match_out("a\nb", "a\nx\nb").is_err());
        }

        #[test]
        fn fragment_retries_later_starts() {
            assert!(match_out("a\nb", "a\nx\na\nb").is_ok());
        }

        #[test]
        fn empty_out_is_a_case_error() {
            let e = err_of(match_out("\n  \n", "a"));
            assert!(e.contains("no fragments"), "{e}");
        }

        #[test]
        fn failure_report_names_the_fragment_and_the_output() {
            let e = err_of(match_out("a\nb", "a\nx"));
            assert!(e.contains("fragment 1") && e.contains("1 of 2"), "{e}");
            assert!(
                e.contains("expected line 2 `b`") && e.contains("   2 | x"),
                "{e}"
            );
        }

        #[test]
        fn err_line_counts_must_agree() {
            assert!(match_err("a\nb", "a").is_err());
            assert!(match_err("a", "a\nb").is_err());
            assert!(match_err("a\nb", "a\nb").is_ok());
        }

        #[test]
        fn err_lines_are_anchored() {
            assert!(match_err("a", "ab").is_err());
            assert!(match_err("a{{.*}}", "ab").is_ok());
            assert!(match_out("a", "ab").is_ok());
        }

        #[test]
        fn out_blank_lines_around_the_expected_file_do_not_matter() {
            assert!(match_out("\n\na\n\n", "a").is_ok());
        }

        #[test]
        fn err_blank_lines_do_not_matter() {
            assert!(match_err("\n a \n\n b\n", "a\n\n\nb\n").is_ok());
        }

        #[test]
        fn err_captures_carry_over_between_lines() {
            assert!(match_err("{{$A:x+}}\n{{$A}}", "xx\nxx").is_ok());
            assert!(match_err("{{$A:x+}}\n{{$A}}", "xx\nx").is_err());
        }
    }
}

mod runner {
    //! Discovery, running and reporting. Directories of `tests/` are phases, files are grouped
    //! into cases, and each case is compiled up to its phase and matched against its expected
    //! file.

    use super::pattern::{match_err, match_out};
    use clap::ValueEnum;
    use imp_lang::Phase;
    use imp_lang::driver::{Ctx, Driver, Stop};
    use imp_lang::{compile, diag::Diagnostic};
    use std::collections::BTreeMap;
    use std::ops::Range;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::Path;

    /// The kind of expected file next to a case's `.imp`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Kind {
        Out,
        Err,
    }

    /// A case found in a phase directory.
    #[derive(Debug, PartialEq, Eq)]
    pub struct Case {
        pub stem: String,
        pub kind: Kind,
    }

    /// Groups the entries `(file name, is a directory)` of one phase directory into cases.
    /// Returns the cases and one message per problem, both sorted by name.
    pub fn discover(entries: &[(String, bool)]) -> (Vec<Case>, Vec<String>) {
        let mut errors = Vec::new();
        // stem -> (has .imp, has .out, has .err)
        let mut stems: BTreeMap<&str, (bool, bool, bool)> = BTreeMap::new();
        for (name, is_dir) in entries {
            if *is_dir {
                errors.push(format!("{name}: subdirectories are not allowed"));
            } else if name.starts_with('.') {
                errors.push(format!("{name}: hidden files are not allowed"));
            } else {
                match name.rsplit_once('.') {
                    Some((stem, "imp")) => stems.entry(stem).or_default().0 = true,
                    Some((stem, "out")) => stems.entry(stem).or_default().1 = true,
                    Some((stem, "err")) => stems.entry(stem).or_default().2 = true,
                    _ => errors.push(format!("{name}: expected a .imp, .out or .err file")),
                }
            }
        }
        let mut cases = Vec::new();
        for (stem, (imp, out, err)) in stems {
            match (imp, out, err) {
                (false, ..) => errors.push(format!("{stem}: expected file without a .imp")),
                (true, false, false) => errors.push(format!("{stem}: no .out or .err file")),
                (true, true, true) => errors.push(format!("{stem}: both .out and .err files")),
                (true, true, false) => cases.push(Case {
                    stem: stem.into(),
                    kind: Kind::Out,
                }),
                (true, false, true) => cases.push(Case {
                    stem: stem.into(),
                    kind: Kind::Err,
                }),
            }
        }
        errors.sort();
        (cases, errors)
    }

    /// `L:C` of byte offset `pos` in `src`, both 1-based, `C` counting characters.
    fn position(src: &str, pos: usize) -> (usize, usize) {
        let before = &src[..pos];
        let line = 1 + before.matches('\n').count();
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        (line, 1 + before[start..].chars().count())
    }

    /// The source text of a span, with `\`, newline, tab and backtick escaped.
    fn escaped(text: &str) -> String {
        let mut s = String::new();
        for c in text.chars() {
            match c {
                '\\' => s.push_str("\\\\"),
                '\n' => s.push_str("\\n"),
                '\t' => s.push_str("\\t"),
                '`' => s.push_str("\\`"),
                c => s.push(c),
            }
        }
        s
    }

    /// `at L:C `text``.
    fn locate(src: &str, span: &Range<usize>) -> String {
        let (l, c) = position(src, span.start);
        format!("{l}:{c} `{}`", escaped(&src[span.clone()]))
    }

    /// The text a `.err` is matched against: per diagnostic the message, `at L:C `text``, and
    /// one `label at ...: msg` line per label, with a blank line between diagnostics.
    pub fn summary(
        src: &str,
        diags: &[(Range<usize>, String, Vec<(Range<usize>, String)>)],
    ) -> String {
        let mut parts = Vec::new();
        for (span, message, labels) in diags {
            let mut s = format!("{message}\n  at {}", locate(src, span));
            for (l, m) in labels {
                s.push_str(&format!("\n  label at {}: {m}", locate(src, l)));
            }
            parts.push(s);
        }
        parts.join("\n\n") + "\n"
    }

    /// The message of a caught panic.
    fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
        let m = p
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| p.downcast_ref::<String>().cloned());
        format!("panicked: {}", m.unwrap_or_else(|| "(no message)".into()))
    }

    /// `summary`, with a panic (a diagnostic span outside the source) as a case failure.
    pub fn guarded_summary(
        src: &str,
        diags: &[(Range<usize>, String, Vec<(Range<usize>, String)>)],
    ) -> Result<String, String> {
        catch_unwind(AssertUnwindSafe(|| summary(src, diags)))
            .map_err(|p| format!("bad diagnostic span; {}", panic_message(p)))
    }

    fn summarise(src: &str, diags: &[Diagnostic]) -> Result<String, String> {
        let ds: Vec<_> = diags
            .iter()
            .map(|d| {
                let labels = d
                    .labels
                    .iter()
                    .map(|(s, m)| (s.range(), m.clone()))
                    .collect();
                (d.span.range(), d.message.clone(), labels)
            })
            .collect();
        guarded_summary(src, &ds)
    }

    /// The first `.out` or `.err` problem, as a case failure.
    fn run_case(root: &Path, phase: Phase, case: &Case) -> Result<(), String> {
        let dir = root.join(phase.name());
        let imp = dir.join(format!("{}.imp", case.stem));
        let ext = if case.kind == Kind::Out { "out" } else { "err" };
        let read =
            |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let src = read(&imp)?;
        let expected = read(&dir.join(format!("{}.{ext}", case.stem)))?;

        let mut ctx = Ctx::new("IMPtest");
        ctx.validate = true;
        ctx.file = format!("{}/{}.imp", phase.name(), case.stem);
        let mut driver = Driver::new(ctx, Some(phase));
        let result =
            catch_unwind(AssertUnwindSafe(|| compile(&mut driver, &src))).map_err(panic_message)?;
        match result {
            Err(Stop::Breakpoint {
                validator_failed: Some(m),
                ..
            }) => Err(format!("the validator failed: {m}")),
            Err(Stop::Breakpoint { text, .. }) => match case.kind {
                Kind::Out => match_out(&expected, &text),
                Kind::Err => Err(format!(
                    "wrong kind: expected errors, but compilation succeeded; output:\n{text}"
                )),
            },
            Err(Stop::Errors(diags)) => {
                let text = summarise(&src, &diags)?;
                match case.kind {
                    Kind::Err => match_err(&expected, &text),
                    Kind::Out => Err(format!("wrong kind: expected no errors; summary:\n{text}")),
                }
            }
            Ok(_) => Err(format!("the pipeline did not stop at {}", phase.name())),
        }
    }

    /// Runs every case under `root` whose `<phase>/<stem>` contains `filter`. Returns the
    /// number of cases run, the discovery errors, and one report per failed case.
    pub fn run_all(root: &Path, filter: Option<&str>) -> (usize, Vec<String>, Vec<String>) {
        let mut discovery = Vec::new();
        let mut failures = Vec::new();
        let mut ran = 0;
        let mut dirs: Vec<_> = std::fs::read_dir(root)
            .unwrap_or_else(|e| panic!("{}: {e}", root.display()))
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().unwrap().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        dirs.sort();
        for name in dirs {
            let Some(phase) = Phase::value_variants()
                .iter()
                .copied()
                .find(|p| p.name() == name)
            else {
                discovery.push(format!("{name}: not a phase name"));
                continue;
            };
            let mut entries: Vec<(String, bool)> = std::fs::read_dir(root.join(&name))
                .unwrap()
                .map(|e| e.unwrap())
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        e.file_type().unwrap().is_dir(),
                    )
                })
                .collect();
            entries.sort();
            let (cases, errors) = discover(&entries);
            discovery.extend(errors.into_iter().map(|e| format!("{name}/{e}")));
            for case in cases {
                let id = format!("{name}/{}", case.stem);
                if filter.is_some_and(|f| !id.contains(f)) {
                    continue;
                }
                ran += 1;
                if let Err(reason) = run_case(root, phase, &case) {
                    failures.push(format!("{id}: {reason}"));
                }
            }
        }
        (ran, discovery, failures)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        type D = Vec<(Range<usize>, String, Vec<(Range<usize>, String)>)>;

        fn one(span: Range<usize>) -> D {
            vec![(span, "msg".into(), vec![])]
        }

        #[test]
        fn one_character_span() {
            assert_eq!(summary("ab\ncd", &one(4..5)), "msg\n  at 2:2 `d`\n");
        }

        #[test]
        fn multi_line_span_shows_newline() {
            assert_eq!(summary("a\nb", &one(0..3)), "msg\n  at 1:1 `a\\nb`\n");
        }

        #[test]
        fn special_characters_are_escaped() {
            assert_eq!(summary("\\`\t", &one(0..3)), "msg\n  at 1:1 `\\\\\\`\\t`\n");
        }

        #[test]
        fn empty_span_in_the_middle() {
            assert_eq!(summary("ab", &one(1..1)), "msg\n  at 1:2 ``\n");
        }

        #[test]
        fn empty_span_at_end_after_final_newline() {
            assert_eq!(summary("a\n", &one(2..2)), "msg\n  at 2:1 ``\n");
        }

        #[test]
        fn column_counts_characters() {
            assert_eq!(summary("é€x", &one(5..6)), "msg\n  at 1:3 `x`\n");
        }

        #[test]
        fn bad_span_is_a_case_failure() {
            let bad = vec![(5..9, "m".to_string(), vec![])];
            let e = guarded_summary("abc", &bad).unwrap_err();
            assert!(e.contains("bad diagnostic span"), "{e}");
        }

        #[test]
        fn label_line_and_blank_line_between_diagnostics() {
            let ds: D = vec![
                (0..1, "m1".into(), vec![(1..2, "why".into())]),
                (2..3, "m2".into(), vec![]),
            ];
            assert_eq!(
                summary("abc", &ds),
                "m1\n  at 1:1 `a`\n  label at 1:2 `b`: why\n\nm2\n  at 1:3 `c`\n"
            );
        }

        fn entries(names: &[&str]) -> Vec<(String, bool)> {
            names.iter().map(|n| (n.to_string(), false)).collect()
        }

        #[test]
        fn valid_pair() {
            let (cases, errors) = discover(&entries(&["a.imp", "a.out", "b.err", "b.imp"]));
            assert!(errors.is_empty());
            assert_eq!(
                cases,
                vec![
                    Case {
                        stem: "a".into(),
                        kind: Kind::Out
                    },
                    Case {
                        stem: "b".into(),
                        kind: Kind::Err
                    },
                ]
            );
        }

        #[test]
        fn orphan_expected_file() {
            let (cases, errors) = discover(&entries(&["a.out"]));
            assert!(cases.is_empty());
            assert_eq!(errors.len(), 1, "{errors:?}");
        }

        #[test]
        fn imp_without_expected_file() {
            assert_eq!(discover(&entries(&["a.imp"])).1.len(), 1);
        }

        #[test]
        fn both_kinds() {
            let (cases, errors) = discover(&entries(&["a.imp", "a.out", "a.err"]));
            assert!(cases.is_empty());
            assert_eq!(errors.len(), 1, "{errors:?}");
        }

        #[test]
        fn unknown_extension_and_dotfile() {
            let (_, errors) = discover(&entries(&["a.txt", ".gitkeep", "noext"]));
            assert_eq!(errors.len(), 3, "{errors:?}");
        }

        #[test]
        fn subdirectory() {
            let (_, errors) = discover(&[("sub".into(), true)]);
            assert_eq!(errors.len(), 1, "{errors:?}");
        }
    }
}

/// Runs every golden case, and reports all failures at once.
/// `IMP_CASE=<phase>/<substr>` limits the run.
#[test]
fn golden() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let filter = std::env::var("IMP_CASE").ok();
    let (ran, discovery, failures) = runner::run_all(&root, filter.as_deref());
    let all: Vec<_> = discovery.iter().chain(&failures).collect();
    let report = all
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    if ran == 0 {
        panic!("no golden case ran (IMP_CASE = {filter:?})\n\n{report}");
    }

    if !all.is_empty() {
        panic!(
            "{} of {ran} golden cases failed, {} discovery errors\n\n{}",
            failures.len(),
            discovery.len(),
            report,
        );
    }
}
