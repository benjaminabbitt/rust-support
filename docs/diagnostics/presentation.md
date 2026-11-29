# presentation diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## presentation-catalog-invalid

```fluent
the { $source } message catalog cannot be loaded: { $ext_err_txt }
```

Args: `ext_err_txt`, `source`.

## presentation-unformattable

```fluent
the message for { $code } cannot be filled in: { $ext_err_txt }
```

Args: `code`, `ext_err_txt`.

## presentation-unknown-code

```fluent
no catalog has a message for { $code }
```

Args: `code`.

## presentation-unknown-format

```fluent
the format { $value } is not one of text or json
```

Args: `value`.
