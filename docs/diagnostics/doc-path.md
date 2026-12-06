# doc-path diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## doc-path-bad-escape

```fluent
the path { $path } has the escape \{ $found } at byte { $at }: only \" and \\ are escapes
```

Args: `at`, `found`, `path`.

## doc-path-bad-index

```fluent
the path { $path } has the index [{ $found }] at byte { $at }: an index is decimal digits
```

Args: `at`, `found`, `path`.

## doc-path-empty-key

```fluent
the path { $path } has an empty key at byte { $at }: an empty key is written ""
```

Args: `at`, `path`.

## doc-path-empty-virtual

```fluent
the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
```

Args: `at`, `path`.

## doc-path-unclosed-quote

```fluent
the path { $path } opens a quote at byte { $at } that never closes
```

Args: `at`, `path`.

## doc-path-unexpected

```fluent
the path { $path } has { $found } at byte { $at }, where a . or a [ is wanted
```

Args: `at`, `found`, `path`.
