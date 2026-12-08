# rushdown-caret

[![Test](https://github.com/fulgas/rushdown-caret/actions/workflows/test.yml/badge.svg)](https://github.com/fulgas/rushdown-caret/actions/workflows/test.yml)
[![Lint](https://github.com/fulgas/rushdown-caret/actions/workflows/lint.yml/badge.svg)](https://github.com/fulgas/rushdown-caret/actions/workflows/lint.yml)
[![Security](https://github.com/fulgas/rushdown-caret/actions/workflows/security.yml/badge.svg)](https://github.com/fulgas/rushdown-caret/actions/workflows/security.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Superscript and insert for [rushdown](https://github.com/yuin/rushdown), the
CommonMark parser for Rust, using caret syntax in the style of
[pymdownx.caret](https://facelessuser.github.io/pymdown-extensions/extensions/caret/).

| Markdown | HTML |
| --- | --- |
| `E=mc^2^` | `E=mc<sup>2</sup>` |
| `^^added text^^` | `<ins>added text</ins>` |
| `^a\ b^` | `<sup>a b</sup>` |
| `^a b^` | `^a b^` (literal) |
| `^ not raised^` | `^ not raised^` (literal) |
| `^^^three^^^` | `^^^three^^^` (literal) |

## Installation

```toml
[dependencies]
rushdown = "0.19"
rushdown-caret = "0.1"
```

The minimum supported Rust version is 1.87, the same as rushdown.

## Usage

Register the parser extension, and the renderer extension if you render with
rushdown's HTML renderer:

```rust
use rushdown::{new_markdown_to_html, parser, renderer::html};
use rushdown_caret::{caret_html_renderer_extension, caret_parser_extension, CaretOptions};

let to_html = new_markdown_to_html::<String>(
    parser::Options::default(),
    html::Options::default(),
    caret_parser_extension(CaretOptions::default()),
    caret_html_renderer_extension(),
);

let mut out = String::new();
to_html(&mut out, "E=mc^2^ and ^^new^^\n").unwrap();
assert_eq!(out, "<p>E=mc<sup>2</sup> and <ins>new</ins></p>\n");
```

If you convert rushdown's tree into a model of your own, register only
`caret_parser_extension` and match the `Superscript` and `Insert` nodes, which
are `KindData::Extension` values:

```rust,ignore
if let KindData::Extension(data) = arena[node].kind_data() {
    if data.as_any().is::<rushdown_caret::Superscript>() { /* ... */ }
    if data.as_any().is::<rushdown_caret::Insert>() { /* ... */ }
}
```

## Options

`CaretOptions` has three switches, all `true` by default:

| Option | Effect |
| --- | --- |
| `superscript` | `^text^` becomes `Superscript` (`<sup>`). |
| `insert` | `^^text^^` becomes `Insert` (`<ins>`). |
| `no_space` | Superscript content may not contain an unescaped space; `\ ` is a space and its backslash is dropped. |

```rust
use rushdown_caret::CaretOptions;

// Superscript only, with spaces allowed inside it.
let options = CaretOptions {
    insert: false,
    no_space: false,
    ..CaretOptions::default()
};
```

## Rules

- Delimiters follow rushdown's emphasis rules: a caret run cannot open before a
  space or close after one.
- One caret is superscript and two are insert. A run of three or more stays
  literal text.
- Formatting nests inside both: `^*x*^` is `<sup><em>x</em></sup>`.
- With `no_space`, a superscript containing an unescaped space is turned back
  into its literal carets and text, and a later valid superscript on the same
  line is unaffected: `x^2^ and y^3^` raises both.
- Every text node keeps its index into the source, so source positions stay
  exact, including where a `\ ` escape was removed.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md). Report vulnerabilities as described in
[SECURITY.md](SECURITY.md).

## License

MIT, the same license as rushdown. See [LICENSE](LICENSE).
