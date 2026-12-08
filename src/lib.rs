//! Carets for superscript `^text^` and insert `^^text^^`, after pymdownx.caret.
//!
//! Markdown has no superscript spelling, so a page that wants one has no way to
//! ask for it. AsciiDoc writes `^text^`, and a neutral document model that
//! carries a superscript node still needs the syntax that produces one.
//!
//! The delimiter rules are rushdown's, not invented here. A caret run may not
//! open or close against a space, which is what keeps `^ not sup^` literal text
//! rather than a span — the same rule AsciiDoc applies to its own carets.
//!
//! One caret is [`Superscript`], two are [`Insert`], three or more are literal.
//! [`CaretOptions`] switches either off and sets `no_space`: superscript content
//! may not hold an unescaped space, and `\ ` publishes as a space. All default on.
//!
//! The parser half ([`caret_parser_extension`]) builds the nodes and the
//! renderer half ([`caret_html_renderer_extension`]) writes `<sup>` and `<ins>`.
//! A caller that reads the node into a document model of its own needs only the
//! first; a caller rendering through rushdown's HTML renderer needs both.

use std::{
    any::TypeId,
    fmt::{self, Write},
    marker::PhantomData,
};

use rushdown::{
    ast::{
        pp_indent, Arena, InlineChars, KindData, NodeKind, NodeRef, NodeType, PrettyPrint,
        WalkStatus,
    },
    parser::{
        self, parse_delimiter, parser_extension, AnyAstTransformer, AnyInlineParser,
        AstTransformer, Delimiter, DelimiterProcessor, InlineParser, NoParserOptions,
        ParserExtension, PRIORITY_EMPHASIS,
    },
    renderer::{
        html::{renderer_extension, RendererExtension},
        BoxRenderNode, Context, NoRendererOptions, NodeRenderer, NodeRendererRegistry, RenderNode,
        TextWrite,
    },
    text::{self, Reader},
    Result,
};

/// A superscript run: `^text^`.
///
/// Carries nothing. The node's place in the tree and its span are what say what
/// was raised; the text inside is its children.
#[derive(Debug, Default)]
pub struct Superscript {}

impl Superscript {
    /// Creates a new [`Superscript`] node.
    pub fn new() -> Self {
        Self {}
    }
}

impl NodeKind for Superscript {
    fn typ(&self) -> NodeType {
        NodeType::Inline
    }

    fn kind_name(&self) -> &'static str {
        "Superscript"
    }
}

impl PrettyPrint for Superscript {
    /// The node has no payload, so its name is all there is to say. Children
    /// are printed by the walk that calls this, so naming the node is what
    /// makes it identifiable in a tree dump instead of an anonymous blank line.
    fn pretty_print(&self, w: &mut dyn Write, _source: &str, level: usize) -> fmt::Result {
        writeln!(w, "{}{}", pp_indent(level), self.kind_name())
    }
}

impl InlineChars for Superscript {}

impl From<Superscript> for KindData {
    fn from(superscript: Superscript) -> Self {
        KindData::Extension(Box::new(superscript))
    }
}

/// An insert run: `^^text^^`, rendered as `<ins>`.
#[derive(Debug, Default)]
pub struct Insert {}

impl Insert {
    /// Creates a new [`Insert`] node.
    pub fn new() -> Self {
        Self {}
    }
}

impl NodeKind for Insert {
    fn typ(&self) -> NodeType {
        NodeType::Inline
    }

    fn kind_name(&self) -> &'static str {
        "Insert"
    }
}

impl PrettyPrint for Insert {
    fn pretty_print(&self, w: &mut dyn Write, _source: &str, level: usize) -> fmt::Result {
        writeln!(w, "{}{}", pp_indent(level), self.kind_name())
    }
}

impl InlineChars for Insert {}

impl From<Insert> for KindData {
    fn from(insert: Insert) -> Self {
        KindData::Extension(Box::new(insert))
    }
}

/// Which caret spellings are read, after pymdownx.caret. All default to on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaretOptions {
    /// `^text^` becomes [`Superscript`].
    pub superscript: bool,
    /// `^^text^^` becomes [`Insert`].
    pub insert: bool,
    /// Superscript content may not hold an unescaped space; `\ ` is a space.
    pub no_space: bool,
}

impl Default for CaretOptions {
    fn default() -> Self {
        Self {
            superscript: true,
            insert: true,
            no_space: true,
        }
    }
}

impl parser::ParserOptions for CaretOptions {}

fn is_delimiter(c: u8) -> bool {
    c == b'^'
}

fn can_open_closer(opener: &Delimiter, closer: &Delimiter) -> bool {
    opener.char() == closer.char()
}

fn on_match(arena: &mut Arena, consumes: usize) -> NodeRef {
    // Two carets on each side are an insert, one is a superscript.
    if consumes == 2 {
        arena.new_node(Insert::new())
    } else {
        arena.new_node(Superscript::new())
    }
}

/// [`InlineParser`] for caret superscript.
#[derive(Debug)]
pub struct SuperscriptParser {
    processor: DelimiterProcessor,
    options: CaretOptions,
}

impl Default for SuperscriptParser {
    fn default() -> Self {
        Self::with_options(CaretOptions::default())
    }
}

impl SuperscriptParser {
    /// Returns a new [`SuperscriptParser`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a parser reading only the spellings `options` enables.
    pub fn with_options(options: CaretOptions) -> Self {
        Self {
            processor: DelimiterProcessor::new(is_delimiter, can_open_closer, on_match),
            options,
        }
    }
}

impl InlineParser for SuperscriptParser {
    fn trigger(&self) -> &[u8] {
        b"^"
    }

    fn parse(
        &self,
        arena: &mut Arena,
        parent_ref: NodeRef,
        reader: &mut text::BlockReader,
        ctx: &mut parser::Context,
    ) -> Option<NodeRef> {
        let precending = reader.precending_charater();
        // Check the run length before pushing a delimiter: a rejected run must
        // leave no delimiter behind, or it could still pair with a later one.
        let (line, _) = reader.peek_line_bytes()?;
        let run = line.iter().take_while(|&&c| c == b'^').count();
        // One caret is superscript, two are insert; anything else is literal.
        // The precending check covers the scanner retrying inside a longer run.
        let enabled = match run {
            1 => self.options.superscript,
            2 => self.options.insert,
            _ => false,
        };
        if !enabled || precending == '^' {
            return None;
        }
        parse_delimiter(arena, parent_ref, reader, 1, &self.processor, ctx)
    }
}

impl From<SuperscriptParser> for AnyInlineParser {
    fn from(parser: SuperscriptParser) -> Self {
        AnyInlineParser::Extension(Box::new(parser))
    }
}

/// Returns a parser extension that reads `^text^` as superscript.
///
/// This half only builds the node. A caller that reads the node into a document
/// model of its own needs nothing more; a caller rendering through rushdown's
/// HTML renderer also wants [`caret_html_renderer_extension`].
pub fn caret_parser_extension(options: CaretOptions) -> impl ParserExtension {
    parser_extension(move |p| {
        p.add_inline_parser(SuperscriptParser::with_options, options, PRIORITY_EMPHASIS);
        if options.superscript && options.no_space {
            p.add_ast_transformer(NoSpaceTransformer::new, NoParserOptions, 0);
        }
    })
}

/// Enforces `no_space` after inline parsing, where a superscript's content is
/// finally known: rushdown's delimiter matching offers no hook to refuse a pair.
///
/// A superscript whose text holds an unescaped space is turned back into its
/// carets and content. In one that is kept, each `\ ` loses its backslash.
/// Every text node it creates indexes the source, so positions stay exact.
#[derive(Debug, Default)]
pub struct NoSpaceTransformer;

impl NoSpaceTransformer {
    /// Returns a new [`NoSpaceTransformer`].
    pub fn new() -> Self {
        Self
    }
}

impl From<NoSpaceTransformer> for AnyAstTransformer {
    fn from(transformer: NoSpaceTransformer) -> Self {
        AnyAstTransformer::Extension(Box::new(transformer))
    }
}

impl AstTransformer for NoSpaceTransformer {
    fn transform(
        &self,
        arena: &mut Arena,
        doc_ref: NodeRef,
        reader: &mut text::BasicReader,
        _context: &mut parser::Context,
    ) {
        let source = reader.source().as_bytes();
        let mut found = vec![];
        collect(arena, doc_ref, &mut |arena, node| {
            if let KindData::Extension(data) = arena[node].kind_data() {
                if data.as_any().is::<Superscript>() {
                    found.push(node);
                }
            }
        });
        // Innermost last in document order; unwrap from the end so a parent's
        // text walk never sees a node already detached.
        for node in found.into_iter().rev() {
            let mut texts = vec![];
            collect(arena, node, &mut |arena, child| {
                if let KindData::Text(text) = arena[child].kind_data() {
                    if let Some(index) = text.index() {
                        texts.push((child, index.start(), index.stop()));
                    }
                }
            });
            let spaced = texts.iter().any(|&(_, start, stop)| {
                (start..stop).any(|at| {
                    source[at].is_ascii_whitespace() && (at == 0 || source[at - 1] != b'\\')
                })
            });
            if spaced {
                unwrap(arena, node, source, &texts);
            } else {
                for (text, start, stop) in texts {
                    drop_space_escapes(arena, text, source, start, stop);
                }
            }
        }
    }
}

/// Visits `node` and every descendant in document order.
fn collect(arena: &Arena, node: NodeRef, visit: &mut impl FnMut(&Arena, NodeRef)) {
    visit(arena, node);
    let mut child = arena[node].first_child();
    while let Some(current) = child {
        collect(arena, current, visit);
        child = arena[current].next_sibling();
    }
}

/// Replaces a superscript with its opening caret, its children and its closing
/// caret, all as source-indexed text.
fn unwrap(arena: &mut Arena, node: NodeRef, source: &[u8], texts: &[(NodeRef, usize, usize)]) {
    let Some(parent) = arena[node].parent() else {
        return;
    };
    let Some(open) = arena[node].pos() else {
        return;
    };
    // The closing caret is the first one after the content's last text byte.
    let after = texts
        .iter()
        .map(|&(_, _, stop)| stop)
        .max()
        .unwrap_or(open + 1);
    let close = source[after..]
        .iter()
        .position(|&c| c == b'^')
        .map(|offset| after + offset);
    let opener = arena.new_node(rushdown::ast::Text::new((open, open + 1)));
    parent.insert_before(arena, node, opener);
    while let Some(child) = arena[node].first_child() {
        child.remove(arena);
        parent.insert_before(arena, node, child);
    }
    if let Some(close) = close {
        let closer = arena.new_node(rushdown::ast::Text::new((close, close + 1)));
        parent.insert_before(arena, node, closer);
    }
    node.remove(arena);
}

/// Splits a text node around each `\ `, dropping the backslash byte.
fn drop_space_escapes(arena: &mut Arena, text: NodeRef, source: &[u8], start: usize, stop: usize) {
    let escapes: Vec<usize> = (start..stop.saturating_sub(1))
        .filter(|&at| source[at] == b'\\' && source[at + 1] == b' ')
        .collect();
    let Some(parent) = arena[text].parent() else {
        return;
    };
    if escapes.is_empty() {
        return;
    }
    let mut from = start;
    for at in escapes {
        if at > from {
            let piece = arena.new_node(rushdown::ast::Text::new((from, at)));
            parent.insert_before(arena, text, piece);
        }
        from = at + 1;
    }
    let piece = arena.new_node(rushdown::ast::Text::new((from, stop)));
    parent.insert_before(arena, text, piece);
    text.remove(arena);
}

/// Writes `<sup>` around a [`Superscript`] node.
///
/// There is nothing to configure and nothing to escape: the element takes no
/// attributes and the text inside it is rendered by the walk, not here.
#[derive(Debug, Clone, Copy, Default)]
pub struct SuperscriptHtmlRenderer<W> {
    _writer: PhantomData<W>,
}

impl<W> SuperscriptHtmlRenderer<W> {
    /// Creates a renderer for the given output writer type.
    pub fn new() -> Self {
        Self {
            _writer: PhantomData,
        }
    }
}

impl<W: TextWrite> RenderNode<W> for SuperscriptHtmlRenderer<W> {
    fn render_node<'a>(
        &self,
        w: &mut W,
        _source: &'a str,
        _arena: &'a Arena,
        _node_ref: NodeRef,
        entering: bool,
        _context: &mut Context,
    ) -> Result<WalkStatus> {
        w.write_str(if entering { "<sup>" } else { "</sup>" })?;
        Ok(WalkStatus::Continue)
    }
}

/// Writes `<ins>` around an [`Insert`] node.
#[derive(Debug, Clone, Copy, Default)]
pub struct InsertHtmlRenderer<W> {
    _writer: PhantomData<W>,
}

impl<W> InsertHtmlRenderer<W> {
    /// Creates a renderer for the given output writer type.
    pub fn new() -> Self {
        Self {
            _writer: PhantomData,
        }
    }
}

impl<W: TextWrite> RenderNode<W> for InsertHtmlRenderer<W> {
    fn render_node<'a>(
        &self,
        w: &mut W,
        _source: &'a str,
        _arena: &'a Arena,
        _node_ref: NodeRef,
        entering: bool,
        _context: &mut Context,
    ) -> Result<WalkStatus> {
        w.write_str(if entering { "<ins>" } else { "</ins>" })?;
        Ok(WalkStatus::Continue)
    }
}

impl<'cb, W> NodeRenderer<'cb, W> for InsertHtmlRenderer<W>
where
    W: TextWrite + 'cb,
{
    fn register_node_renderer_fn(self, nrr: &mut impl NodeRendererRegistry<'cb, W>) {
        nrr.register_node_renderer_fn(TypeId::of::<Insert>(), BoxRenderNode::new(self));
    }
}

impl<'cb, W> NodeRenderer<'cb, W> for SuperscriptHtmlRenderer<W>
where
    W: TextWrite + 'cb,
{
    fn register_node_renderer_fn(self, nrr: &mut impl NodeRendererRegistry<'cb, W>) {
        nrr.register_node_renderer_fn(TypeId::of::<Superscript>(), BoxRenderNode::new(self));
    }
}

/// Returns a renderer extension that writes [`Superscript`] as `<sup>` and [`Insert`] as `<ins>`.
///
/// Pair it with [`caret_parser_extension`] in `new_markdown_to_html`; on its own
/// it has no node to match. A caller with its own renderer needs neither.
pub fn caret_html_renderer_extension<'cb, W>() -> impl RendererExtension<'cb, W>
where
    W: TextWrite + 'cb,
{
    renderer_extension(move |r| {
        r.add_node_renderer(SuperscriptHtmlRenderer::new, NoRendererOptions);
        r.add_node_renderer(InsertHtmlRenderer::new, NoRendererOptions);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rushdown::{
        new_markdown_to_html,
        parser::Options,
        renderer::html::{self, NO_EXTENSIONS},
    };

    /// Parses `source` and renders it with both halves of the extension.
    fn render(source: &str) -> String {
        render_with(source, CaretOptions::default())
    }

    fn render_with(source: &str, options: CaretOptions) -> String {
        let to_html = new_markdown_to_html::<String>(
            Options::default(),
            html::Options::default(),
            caret_parser_extension(options),
            caret_html_renderer_extension(),
        );
        let mut out = String::new();
        to_html(&mut out, source).expect("rendering a caret page must not fail");
        out
    }

    /// The common case: an exponent, with the text around it untouched.
    #[test]
    fn caret_renders_superscript() {
        let html = render("Energy is E=mc^2^.\n");
        assert!(html.contains("E=mc<sup>2</sup>"), "got:\n{html}");
        assert!(html.contains("Energy is"), "got:\n{html}");
    }

    /// A caret touching a space opens nothing. This is the extension's own rule
    /// and the one AsciiDoc also applies, though for a different reason.
    #[test]
    fn a_caret_against_a_space_stays_literal() {
        let html = render("About ^ not sup^ at all.\n");
        assert!(!html.contains("<sup>"), "got:\n{html}");
        assert!(
            html.contains('^'),
            "the carets must survive as text:\n{html}"
        );
    }

    /// Superscript has exactly one spelling; a doubled caret is never `<sup>`.
    #[test]
    fn a_doubled_caret_is_not_superscript() {
        assert!(
            render("a^x^b\n").contains("<sup>x</sup>"),
            "a single caret must raise"
        );
        let html = render("a^^x^^b\n");
        assert!(
            !html.contains("<sup>"),
            "a doubled caret must not be superscript, got:\n{html}"
        );
    }

    /// A run of three or more carets stays literal text. Without the length
    /// check `^^^` would open a span and swallow the rest of the paragraph.
    #[test]
    fn a_run_of_three_carets_stays_literal() {
        let html = render("This will ^^^not^^^ strike.\n");
        assert!(!html.contains("<sup>"), "got:\n{html}");
        assert!(
            html.contains("^^^"),
            "the run must survive as text:\n{html}"
        );
    }

    /// Script content is inline content, so formatting inside it still applies.
    /// The renderer wraps what the walk produces; it does not flatten it.
    #[test]
    fn superscript_nests_inline_formatting() {
        let html = render("A ^*bold*^ superscript.\n");
        assert!(html.contains("<sup><em>bold</em></sup>"), "got:\n{html}");
    }

    /// Adding the extension must not change a page that has no carets: the
    /// renderer matches on the node type, and a caret-free page never builds
    /// one. This is the guard against a stray `<sup>` leaking into every page.
    #[test]
    fn a_page_without_carets_is_unchanged() {
        let source = "Just **text**.\n";
        let mut baseline = String::new();
        new_markdown_to_html::<String>(
            Options::default(),
            html::Options::default(),
            parser_extension(|_| {}),
            NO_EXTENSIONS,
        )(&mut baseline, source)
        .expect("the baseline render must not fail");
        assert_eq!(baseline, render(source), "carets changed a caret-free page");
        assert_eq!(baseline, "<p>Just <strong>text</strong>.</p>\n");
    }

    /// A tree dump has to name the node. The node carries no payload, so before
    /// this the dump showed an indented blank line with nothing to identify it.
    #[test]
    fn pretty_print_names_the_node_at_its_indent() {
        let mut out = String::new();
        Superscript::new()
            .pretty_print(&mut out, "", 2)
            .expect("pretty_print must not fail");
        assert_eq!(out, "    Superscript\n");
    }

    /// A doubled caret is an insert by default.
    #[test]
    fn a_doubled_caret_inserts() {
        let html = render("Text ^^added here^^ now.\n");
        assert!(
            html.contains("Text <ins>added here</ins> now."),
            "got:\n{html}"
        );
    }

    /// Insert switched off leaves the doubled caret literal.
    #[test]
    fn insert_off_keeps_a_doubled_caret_literal() {
        let options = CaretOptions {
            insert: false,
            ..CaretOptions::default()
        };
        let html = render_with("a ^^x^^ b\n", options);
        assert!(!html.contains("<ins>"), "got:\n{html}");
        assert!(html.contains("^^x^^"), "got:\n{html}");
    }

    /// Superscript switched off leaves a single caret literal; insert still works.
    #[test]
    fn superscript_off_keeps_a_single_caret_literal() {
        let options = CaretOptions {
            superscript: false,
            ..CaretOptions::default()
        };
        let html = render_with("E=mc^2^ and ^^new^^\n", options);
        assert!(!html.contains("<sup>"), "got:\n{html}");
        assert!(html.contains("mc^2^"), "got:\n{html}");
        assert!(html.contains("<ins>new</ins>"), "got:\n{html}");
    }

    /// With `no_space` (the default) an unescaped space keeps the carets literal.
    #[test]
    fn a_space_inside_superscript_keeps_it_literal() {
        let html = render("Not ^a b^ raised.\n");
        assert!(!html.contains("<sup>"), "got:\n{html}");
        assert!(html.contains("Not ^a b^ raised."), "got:\n{html}");
    }

    /// An escaped space is allowed and publishes as a plain space.
    #[test]
    fn an_escaped_space_is_allowed_inside_superscript() {
        let html = render("Raised ^a\\ b^ here.\n");
        assert!(html.contains("Raised <sup>a b</sup> here."), "got:\n{html}");
    }

    /// A rejected span does not swallow a later valid one on the same line.
    #[test]
    fn a_rejected_span_leaves_later_carets_working() {
        let html = render("x^2^ and y^3^\n");
        assert!(
            html.contains("x<sup>2</sup> and y<sup>3</sup>"),
            "got:\n{html}"
        );
    }

    /// `no_space` off restores the plain delimiter rules.
    #[test]
    fn no_space_off_allows_inner_spaces() {
        let options = CaretOptions {
            no_space: false,
            ..CaretOptions::default()
        };
        let html = render_with("Now ^a b^ raised.\n", options);
        assert!(html.contains("<sup>a b</sup>"), "got:\n{html}");
    }
}

/// Compiles the README's examples as doctests, so they cannot drift.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
