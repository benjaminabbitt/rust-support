# duration-text diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## duration-text-calendar-unit

```fluent
{ $text } has a year or a month, which has no fixed length
```

Args: `text`.

Fix:

```fluent
count it in days or weeks, such as 365d or 4w
```

## duration-text-empty

```fluent
no span given: write a number and a unit, such as 5m, 1h30m or 2d, or a date such as 2026-01-01
```

Args: none.

Fix:

```fluent
write a span such as 90m, or the word now
```

## duration-text-invalid-date

```fluent
{ $text } is not a date: write it as YYYY-MM-DD, such as 2026-01-01
```

Args: `text`.

## duration-text-malformed

```fluent
{ $text } is not a span: { $ext_err_txt }
```

Args: `ext_err_txt`, `text`.

Fix:

```fluent
write a number and a unit, such as 90m, 1h30m, 2 days or 1.5h (the units are d, h, m, s, ms, us and ns, and w for weeks)
```

## duration-text-negative

```fluent
{ $text } is before nothing: a span here is not negative
```

Args: `text`.

Fix:

```fluent
write it without a sign or an ago
```

## duration-text-out-of-range

```fluent
{ $text } is longer than a span or a date can hold
```

Args: `text`.
